// Package procs — sinh/dừng tiến trình con (nhân bot, dashboard) và giữ ĐẦU RA gần nhất của chúng.
//
// Cách ly & "tắt gọn gàng": mỗi tiến trình con được đưa vào MỘT job object riêng có cờ
// KILL_ON_JOB_CLOSE ⇒ (a) dừng riêng từng tiến trình bằng TerminateJobObject, (b) khi vỏ thoát
// (kể cả bị tắt bất ngờ), Windows tắt luôn tiến trình con — không để lại node.exe mồ côi.
// Không dùng mạng; không đọc/ghi `.env`.
package procs

import (
	"bufio"
	"fmt"
	"io"
	"os/exec"
	"strings"
	"sync"
	"syscall"
	"time"
	"unsafe"

	"athshell/internal/winapi"
)

// maxOutputLines là số dòng đầu ra giữ lại trong bộ nhớ cho mỗi tiến trình con.
const maxOutputLines = 400

// Spec mô tả một tiến trình cần chạy.
type Spec struct {
	Program string
	Args    []string
	Dir     string
	Env     []string
}

// Snapshot là ảnh chụp trạng thái một tiến trình con.
type Snapshot struct {
	Running   bool
	PID       int
	UptimeMs  int64
	ExitCode  *int
	StoppedAt time.Time
	Program   string
	Args      []string
	Lines     []string
}

// Managed là một tiến trình con do vỏ quản lý.
type Managed struct {
	Name string
	// OnChange được gọi (không chặn UI) mỗi khi có dòng mới hoặc tiến trình kết thúc.
	OnChange func()

	mu        sync.Mutex
	cmd       *exec.Cmd
	job       uintptr
	pid       int
	startedAt time.Time
	exitCode  *int
	stoppedAt time.Time
	lines     []string
	spec      Spec
	jobFailed bool
}

// New tạo bộ quản lý cho một tiến trình (chưa chạy).
func New(name string) *Managed {
	return &Managed{Name: name, OnChange: func() {}}
}

// ErrAlreadyRunning trả khi cố chạy trong lúc đang chạy.
var ErrAlreadyRunning = fmt.Errorf("tiến trình đang chạy")

// Start chạy tiến trình con. Trả lỗi nếu không tạo được tiến trình.
func (m *Managed) Start(spec Spec) error {
	m.mu.Lock()
	if m.cmd != nil && m.runningLocked() {
		m.mu.Unlock()
		return ErrAlreadyRunning
	}
	m.mu.Unlock()

	cmd := exec.Command(spec.Program, spec.Args...)
	cmd.Dir = spec.Dir
	if len(spec.Env) > 0 {
		cmd.Env = spec.Env
	}
	cmd.SysProcAttr = &syscall.SysProcAttr{CreationFlags: winapi.CREATE_NO_WINDOW | winapi.CREATE_NEW_PROCESS_GROUP}
	stdout, err := cmd.StdoutPipe()
	if err != nil {
		return err
	}
	stderr, err := cmd.StderrPipe()
	if err != nil {
		return err
	}
	if err := cmd.Start(); err != nil {
		return fmt.Errorf("không chạy được %s: %w", spec.Program, err)
	}

	job, jobErr := newKillOnCloseJob()
	assigned := false
	if jobErr == nil {
		if err := assignToJob(job, cmd.Process.Pid); err == nil {
			assigned = true
		} else {
			jobErr = err
		}
	}

	m.mu.Lock()
	m.cmd = cmd
	m.spec = spec
	m.pid = cmd.Process.Pid
	m.startedAt = time.Now()
	m.exitCode = nil
	m.lines = nil
	m.job = job
	m.jobFailed = !assigned
	m.mu.Unlock()

	m.note(fmt.Sprintf("[vỏ] đã chạy: %s %s (pid %d)", spec.Program, strings.Join(spec.Args, " "), cmd.Process.Pid))
	if jobErr != nil {
		// Không vào được job object: vẫn chạy, nhưng phải nói rõ là mất bảo đảm tắt theo cây.
		m.note("[vỏ] CẢNH BÁO: không gán được tiến trình vào job object (" + jobErr.Error() + ") ⇒ khi vỏ thoát sẽ dừng bằng taskkill /T")
	}

	go m.pump(stdout)
	go m.pump(stderr)
	go m.wait()
	return nil
}

func (m *Managed) pump(r io.ReadCloser) {
	defer r.Close()
	sc := bufio.NewScanner(r)
	sc.Buffer(make([]byte, 0, 64*1024), 1<<20)
	for sc.Scan() {
		line := strings.TrimRight(sc.Text(), "\r")
		if strings.TrimSpace(line) == "" {
			continue
		}
		m.note(line)
	}
}

func (m *Managed) wait() {
	err := m.cmd.Wait()
	code := 0
	if err != nil {
		if ee, ok := err.(*exec.ExitError); ok {
			code = ee.ExitCode()
		} else {
			code = -1
		}
	}
	m.mu.Lock()
	m.exitCode = &code
	m.stoppedAt = time.Now()
	if m.job != 0 {
		winapi.CloseHandle.Call(m.job)
		m.job = 0
	}
	m.cmd = nil
	m.mu.Unlock()
	m.note(fmt.Sprintf("[vỏ] tiến trình đã kết thúc (mã thoát %d)", code))
	m.OnChange()
}

func (m *Managed) note(line string) {
	m.mu.Lock()
	m.lines = append(m.lines, line)
	if len(m.lines) > maxOutputLines {
		m.lines = m.lines[len(m.lines)-maxOutputLines:]
	}
	m.mu.Unlock()
	m.OnChange()
}

func (m *Managed) runningLocked() bool {
	return m.cmd != nil && m.exitCode == nil
}

// Running cho biết tiến trình con có đang chạy.
func (m *Managed) Running() bool {
	m.mu.Lock()
	defer m.mu.Unlock()
	return m.runningLocked()
}

// Snapshot trả ảnh chụp trạng thái để UI vẽ.
func (m *Managed) Snapshot() Snapshot {
	m.mu.Lock()
	defer m.mu.Unlock()
	s := Snapshot{
		Running:   m.runningLocked(),
		PID:       m.pid,
		ExitCode:  m.exitCode,
		StoppedAt: m.stoppedAt,
		Program:   m.spec.Program,
		Args:      append([]string{}, m.spec.Args...),
		Lines:     append([]string{}, m.lines...),
	}
	if s.Running {
		s.UptimeMs = time.Since(m.startedAt).Milliseconds()
	}
	return s
}

// Stop dừng tiến trình con (cả cây). Trả mã thoát sau khi dừng, hoặc lỗi.
func (m *Managed) Stop() error {
	m.mu.Lock()
	job := m.job
	pid := m.pid
	cmd := m.cmd
	running := m.runningLocked()
	m.mu.Unlock()
	if !running || cmd == nil {
		return nil
	}
	var stopErr error
	if job != 0 {
		r, _, err := winapi.TerminateJobObject.Call(job, 1)
		if r == 0 {
			stopErr = fmt.Errorf("TerminateJobObject lỗi: %v", err)
		}
	}
	if stopErr != nil || job == 0 {
		// Đường dự phòng: taskkill cả cây (kể cả tiến trình cháu).
		kill := exec.Command("taskkill", "/PID", fmt.Sprint(pid), "/T", "/F")
		kill.SysProcAttr = &syscall.SysProcAttr{CreationFlags: winapi.CREATE_NO_WINDOW}
		if out, err := kill.CombinedOutput(); err != nil {
			return fmt.Errorf("không dừng được pid %d: %v (%s)", pid, err, strings.TrimSpace(string(out)))
		}
	}
	m.note(fmt.Sprintf("[vỏ] đã yêu cầu dừng pid %d", pid))
	// Chờ tối đa 6 giây cho tiến trình thoát hẳn (tránh UI nói "đã dừng" khi chưa dừng).
	deadline := time.Now().Add(6 * time.Second)
	for time.Now().Before(deadline) {
		if !m.Running() {
			return nil
		}
		time.Sleep(100 * time.Millisecond)
	}
	return fmt.Errorf("tiến trình pid %d chưa thoát sau 6 giây", pid)
}

// newKillOnCloseJob tạo job object với cờ KILL_ON_JOB_CLOSE.
func newKillOnCloseJob() (uintptr, error) {
	h, _, err := winapi.CreateJobObjectW.Call(0, 0)
	if h == 0 {
		return 0, fmt.Errorf("CreateJobObjectW: %v", err)
	}
	info := winapi.JOBOBJECT_EXTENDED_LIMIT_INFORMATION{}
	info.BasicLimitInformation.LimitFlags = winapi.JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
	r, _, serr := winapi.SetInformationJobObject.Call(h, winapi.JobObjectExtendedLimitInformation,
		uintptr(unsafe.Pointer(&info)), unsafe.Sizeof(info))
	if r == 0 {
		winapi.CloseHandle.Call(h)
		return 0, fmt.Errorf("SetInformationJobObject: %v", serr)
	}
	return h, nil
}

// assignToJob gán tiến trình (theo pid) vào job object.
func assignToJob(job uintptr, pid int) error {
	h, _, err := winapi.OpenProcess.Call(winapi.PROCESS_SET_QUOTA|winapi.PROCESS_TERMINATE, 0, uintptr(pid))
	if h == 0 {
		return fmt.Errorf("OpenProcess(pid=%d): %v", pid, err)
	}
	defer winapi.CloseHandle.Call(h)
	r, _, aerr := winapi.AssignProcessToJobObject.Call(job, h)
	if r == 0 {
		return fmt.Errorf("AssignProcessToJobObject(pid=%d): %v", pid, aerr)
	}
	return nil
}
