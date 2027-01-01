use usvg::Transform;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Affine {
    pub(super) a: f64,
    pub(super) b: f64,
    pub(super) c: f64,
    pub(super) d: f64,
    pub(super) e: f64,
    pub(super) f: f64,
}

impl Affine {
    pub(super) const IDENTITY: Affine = Affine::new(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);

    pub(super) const fn new(a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) -> Affine {
        Affine { a, b, c, d, e, f }
    }

    pub(super) fn then(self, next: Affine) -> Affine {
        Affine::new(
            self.a * next.a + self.b * next.c,
            self.a * next.b + self.b * next.d,
            self.c * next.a + self.d * next.c,
            self.c * next.b + self.d * next.d,
            self.e * next.a + self.f * next.c + next.e,
            self.e * next.b + self.f * next.d + next.f,
        )
    }

    pub(super) fn invert(self) -> Option<Affine> {
        let determinant = self.a * self.d - self.b * self.c;
        if !determinant.is_finite() || determinant.abs() < 1e-12 {
            return None;
        }
        Some(Affine::new(
            self.d / determinant,
            -self.b / determinant,
            -self.c / determinant,
            self.a / determinant,
            (self.c * self.f - self.d * self.e) / determinant,
            (self.b * self.e - self.a * self.f) / determinant,
        ))
    }

    pub(super) fn is_identity(self) -> bool {
        self == Affine::IDENTITY
    }

    pub(super) fn operands(self) -> String {
        [self.a, self.b, self.c, self.d, self.e, self.f]
            .map(super::stream::num)
            .join(" ")
    }
}

impl From<Transform> for Affine {
    fn from(transform: Transform) -> Affine {
        Affine::new(
            f64::from(transform.sx),
            f64::from(transform.ky),
            f64::from(transform.kx),
            f64::from(transform.sy),
            f64::from(transform.tx),
            f64::from(transform.ty),
        )
    }
}
