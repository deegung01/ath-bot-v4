package keys

import (
	"math/big"
)

// secp256k1 (y² = x³ + 7) — cài đặt affine, đủ nhanh cho MỘT phép nhân vô hướng (~ms).
var (
	// P là số nguyên tố trường hữu hạn.
	P, _ = new(big.Int).SetString("fffffffffffffffffffffffffffffffffffffffffffffffffffffffefffffc2f", 16)
	// N là bậc của nhóm (order).
	N, _ = new(big.Int).SetString("fffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141", 16)
	// G là điểm sinh.
	G = &Point{
		X: mustHex("79be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798"),
		Y: mustHex("483ada7726a3c4655da4fbfc0e1108a8fd17b448a68554199c47d08ffb10d4b8"),
	}
	curveB = big.NewInt(7)
)

func mustHex(s string) *big.Int {
	v, ok := new(big.Int).SetString(s, 16)
	if !ok {
		panic("hằng số secp256k1 sai: " + s)
	}
	return v
}

// Point là điểm trên đường cong; X == nil ⇒ điểm vô cực.
type Point struct{ X, Y *big.Int }

func (p *Point) isInfinity() bool { return p == nil || p.X == nil }

func modP(v *big.Int) *big.Int {
	r := new(big.Int).Mod(v, P)
	if r.Sign() < 0 {
		r.Add(r, P)
	}
	return r
}

// IsOnCurve kiểm y² = x³ + 7 (mod P).
func IsOnCurve(p *Point) bool {
	if p.isInfinity() {
		return false
	}
	lhs := modP(new(big.Int).Mul(p.Y, p.Y))
	rhs := modP(new(big.Int).Add(new(big.Int).Mul(new(big.Int).Mul(p.X, p.X), p.X), curveB))
	return lhs.Cmp(rhs) == 0
}

func pointDouble(p *Point) *Point {
	if p.isInfinity() || p.Y.Sign() == 0 {
		return &Point{}
	}
	// λ = 3x² / 2y   (a = 0)
	num := new(big.Int).Mul(big.NewInt(3), new(big.Int).Mul(p.X, p.X))
	den := new(big.Int).Mul(big.NewInt(2), p.Y)
	den.ModInverse(modP(den), P)
	if den == nil {
		return &Point{}
	}
	lambda := modP(new(big.Int).Mul(num, den))
	x3 := modP(new(big.Int).Sub(new(big.Int).Mul(lambda, lambda), new(big.Int).Mul(big.NewInt(2), p.X)))
	y3 := modP(new(big.Int).Sub(new(big.Int).Mul(lambda, new(big.Int).Sub(p.X, x3)), p.Y))
	return &Point{X: x3, Y: y3}
}

func pointAdd(a, b *Point) *Point {
	if a.isInfinity() {
		return &Point{X: new(big.Int).Set(b.X), Y: new(big.Int).Set(b.Y)}
	}
	if b.isInfinity() {
		return &Point{X: new(big.Int).Set(a.X), Y: new(big.Int).Set(a.Y)}
	}
	if a.X.Cmp(b.X) == 0 {
		if modP(new(big.Int).Add(a.Y, b.Y)).Sign() == 0 {
			return &Point{}
		}
		return pointDouble(a)
	}
	num := new(big.Int).Sub(b.Y, a.Y)
	den := new(big.Int).Sub(b.X, a.X)
	den.ModInverse(modP(den), P)
	if den == nil {
		return &Point{}
	}
	lambda := modP(new(big.Int).Mul(num, den))
	x3 := modP(new(big.Int).Sub(new(big.Int).Sub(new(big.Int).Mul(lambda, lambda), a.X), b.X))
	y3 := modP(new(big.Int).Sub(new(big.Int).Mul(lambda, new(big.Int).Sub(a.X, x3)), a.Y))
	return &Point{X: x3, Y: y3}
}

// ScalarMult tính k·base (double-and-add, quét bit từ cao xuống thấp).
func ScalarMult(k *big.Int, base *Point) *Point {
	res := &Point{}
	if k.Sign() == 0 {
		return res
	}
	for i := k.BitLen() - 1; i >= 0; i-- {
		res = pointDouble(res)
		if k.Bit(i) == 1 {
			res = pointAdd(res, base)
		}
	}
	return res
}
