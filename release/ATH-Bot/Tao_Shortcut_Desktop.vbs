' ==============================================================================
' TIỆN ÍCH TẠO LỐI TẮT DESKTOP — ATH BOT (COMMERCIAL EDITION)
' 100% Native VBScript / Windows Script Host COM — Tuyệt đối KHÔNG dùng file .bat
' ==============================================================================

Option Explicit

Dim objShell, objFSO, strScriptDir, strDesktop, strExePath, strIconPath, objShortcut

Set objShell = CreateObject("WScript.Shell")
Set objFSO = CreateObject("Scripting.FileSystemObject")

strScriptDir = objFSO.GetParentFolderName(WScript.ScriptFullName)
strDesktop = objShell.SpecialFolders("Desktop")
strExePath = strScriptDir & "\ATH-Bot.exe"
strIconPath = strScriptDir & "\ath_bot.ico"

If Not objFSO.FileExists(strExePath) Then
    MsgBox "LỖI: Không tìm thấy tệp 'ATH-Bot.exe' tại thư mục:" & vbCrLf & _
           strScriptDir & vbCrLf & vbCrLf & _
           "Vui lòng đảm bảo bạn đã giải nén toàn bộ gói phần mềm trước khi chạy tiện ích này.", _
           vbCritical, "ATH Bot — Lỗi Khởi Tạo"
    WScript.Quit 1
End If

On Error Resume Next
Set objShortcut = objShell.CreateShortcut(strDesktop & "\ATH Bot.lnk")
objShortcut.TargetPath = strExePath
objShortcut.WorkingDirectory = strScriptDir
If objFSO.FileExists(strIconPath) Then
    objShortcut.IconLocation = strIconPath & ",0"
Else
    objShortcut.IconLocation = strExePath & ",0"
End If
objShortcut.Description = "ATH Bot — Phần Mềm Giao Dịch Tự Động Chuyên Nghiệp"
objShortcut.Save

If Err.Number <> 0 Then
    MsgBox "Không thể tạo lối tắt trên Desktop: " & Err.Description, vbExclamation, "ATH Bot"
Else
    MsgBox "ĐÃ TẠO THÀNH CÔNG LỐI TẮT 'ATH Bot' TRÊN MÀN HÌNH DESKTOP!" & vbCrLf & vbCrLf & _
           "• Tệp thực thi: " & strExePath & vbCrLf & _
           "• Màn hình: " & strDesktop & "\ATH Bot.lnk" & vbCrLf & vbCrLf & _
           "Bây giờ bạn có thể nhấp đúp vào biểu tượng ATH Bot trên Desktop để khởi chạy phần mềm.", _
           vbInformation, "ATH Bot — Thông Báo"
End If
