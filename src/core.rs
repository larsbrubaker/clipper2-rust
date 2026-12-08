//! Core types and structures for Clipper2
//!
//! Direct port from clipper.core.h
//! This module contains the fundamental data types and basic operations

use num_traits::{Float, Num, Zero};
use std::fmt::{Debug, Display};

/// Fill rule determines how polygons with self-intersections are filled
/// Direct port from clipper.core.h line 108
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(C)]
pub enum FillRule {
    /// Even-odd fill rule (also known as Alternate)
    #[default]
    EvenOdd,
    /// Non-zero fill rule (also known as Winding)
    NonZero,
    /// Positive fill rule
    Positive,
    /// Negative fill rule
    Negative,
}

/// Location of a point relative to a rectangle
/// Direct port from clipper.rectclip.h line 20
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(C)]
pub enum Location {
    Left,
    Top,
    Right,
    Bottom,
    Inside,
}

/// Exception type for Clipper2 errors
/// Direct port from clipper.core.h line 27
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clipper2Exception {
    description: String,
}

impl Clipper2Exception {
    pub fn new(description: &str) -> Self {
        Self {
            description: description.to_string(),
        }
    }

    pub fn description(&self) -> &str {
        &self.description
    }
}

impl Display for Clipper2Exception {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Clipper2Exception: {}", self.description)
    }
}

impl std::error::Error for Clipper2Exception {}

/// Handle errors by throwing appropriate exceptions
/// Direct port from clipper.core.h line 73
pub fn do_error(error_code: i32) -> Result<(), Clipper2Exception> {
    use errors::*;

    match error_code {
        PRECISION_ERROR_I => Err(Clipper2Exception::new(PRECISION_ERROR)),
        SCALE_ERROR_I => Err(Clipper2Exception::new(SCALE_ERROR)),
        NON_PAIR_ERROR_I => Err(Clipper2Exception::new(NON_PAIR_ERROR)),
        UNDEFINED_ERROR_I => Err(Clipper2Exception::new(UNDEFINED_ERROR)),
        RANGE_ERROR_I => Err(Clipper2Exception::new(RANGE_ERROR)),
        _ => Err(Clipper2Exception::new("Unknown error")),
    }
}

/// Constants matching C++ implementation
/// Direct port from clipper.core.h line 55-71
pub mod constants {
    /// PI constant
    pub const PI: f64 = std::f64::consts::PI;

    /// Maximum decimal precision for clipper operations
    pub const CLIPPER2_MAX_DEC_PRECISION: i32 = 8;

    /// Maximum coordinate value (INT64_MAX >> 2)
    pub const MAX_COORD: i64 = i64::MAX >> 2;
    /// Minimum coordinate value  
    pub const MIN_COORD: i64 = -MAX_COORD;
    /// Invalid coordinate sentinel
    pub const INVALID: i64 = i64::MAX;
    /// Maximum coordinate as double
    pub const MAX_COORD_D: f64 = MAX_COORD as f64;
    /// Minimum coordinate as double
    pub const MIN_COORD_D: f64 = MIN_COORD as f64;
    /// Maximum double value
    pub const MAX_DBL: f64 = f64::MAX;
}

/// Error constants matching C++ implementation
pub mod errors {
    /// Precision exceeds the permitted range
    pub const PRECISION_ERROR: &str = "Precision exceeds the permitted range";
    /// Values exceed permitted range
    pub const RANGE_ERROR: &str = "Values exceed permitted range";
    /// Invalid scale (either 0 or too large)
    pub const SCALE_ERROR: &str = "Invalid scale (either 0 or too large)";
    /// There must be 2 values for each coordinate
    pub const NON_PAIR_ERROR: &str = "There must be 2 values for each coordinate";
    /// There is an undefined error in Clipper2
    pub const UNDEFINED_ERROR: &str = "There is an undefined error in Clipper2";

    /// Error codes (2^n) - non-fatal
    pub const PRECISION_ERROR_I: i32 = 1;
    /// Error codes (2^n) - non-fatal  
    pub const SCALE_ERROR_I: i32 = 2;
    /// Error codes (2^n) - non-fatal
    pub const NON_PAIR_ERROR_I: i32 = 4;
    /// Error codes (2^n) - fatal
    pub const UNDEFINED_ERROR_I: i32 = 32;
    /// Error codes (2^n)
    pub const RANGE_ERROR_I: i32 = 64;
}

/// Z coordinate type when the `using_z` feature is enabled
/// Direct port from clipper.core.h line 111 (z_type)
#[cfg(feature = "using_z")]
pub type ZType = i64;

/// 2D point with generic numeric type
/// Direct port from clipper.core.h line 117
#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct Point<T> {
    pub x: T,
    pub y: T,
    #[cfg(feature = "using_z")]
    pub z: ZType,
}

// Manual impl because equality must ignore z: C++ operator== compares only
// x and y even under USINGZ, and set_z's vertex-inheritance depends on that.
impl<T> PartialEq for Point<T>
where
    T: PartialEq,
{
    fn eq(&self, other: &Self) -> bool {
        self.x == other.x && self.y == other.y
    }
}

impl<T> Point<T>
where
    T: Num + Copy,
{
    /// Create a new point
    pub fn new(x: T, y: T) -> Self {
        Self {
            x,
            y,
            #[cfg(feature = "using_z")]
            z: 0,
        }
    }

    /// Create a new point with an explicit z value
    /// Direct port from clipper.core.h Point(x, y, z) constructor
    #[cfg(feature = "using_z")]
    pub fn new_z(x: T, y: T, z: ZType) -> Self {
        Self { x, y, z }
    }

    /// Create a zero point
    pub fn zero() -> Self
    where
        T: Zero,
    {
        Self {
            x: T::zero(),
            y: T::zero(),
            #[cfg(feature = "using_z")]
            z: ZType::zero(),
        }
    }
}

impl<T> Point<T>
where
    T: Num + Copy,
{
    /// Add two points
    // z is zeroed (not propagated): C++ operator+ builds the result with
    // Point(x, y), which default-initializes z. Only scaling preserves z.
    pub fn add_point(self, other: Self) -> Self {
        Self {
            x: self.x + other.x,
            y: self.y + other.y,
            #[cfg(feature = "using_z")]
            z: 0,
        }
    }

    /// Subtract two points
    pub fn sub_point(self, other: Self) -> Self {
        Self {
            x: self.x - other.x,
            y: self.y - other.y,
            #[cfg(feature = "using_z")]
            z: 0,
        }
    }
}

impl<T> Point<T>
where
    T: Copy + std::ops::Neg<Output = T>,
{
    /// Negate a point; the result's z is 0
    /// Direct port from clipper.core.h Point::operator-()
    pub fn negate(self) -> Self {
        Self {
            x: -self.x,
            y: -self.y,
            #[cfg(feature = "using_z")]
            z: 0,
        }
    }

    /// Negate x and y, keeping z
    /// Direct port from clipper.core.h Point::Negate
    pub fn negate_in_place(&mut self) {
        self.x = -self.x;
        self.y = -self.y;
    }
}

impl<T> Point<T>
where
    T: Num + Copy + PartialOrd,
{
    /// Scale a point by a floating-point factor  
    pub fn scale<F>(self, scale: F) -> Point<F>
    where
        F: Float,
        T: Into<F>,
    {
        Point {
            x: self.x.into() * scale,
            y: self.y.into() * scale,
            #[cfg(feature = "using_z")]
            z: self.z,
        }
    }
}

// Operator overloads matching C++
impl<T> std::ops::Add for Point<T>
where
    T: Num + Copy,
{
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        self.add_point(rhs)
    }
}

impl<T> std::ops::Sub for Point<T>
where
    T: Num + Copy,
{
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        self.sub_point(rhs)
    }
}

impl<T> std::ops::Neg for Point<T>
where
    T: Copy + std::ops::Neg<Output = T>,
{
    type Output = Self;

    fn neg(self) -> Self::Output {
        self.negate()
    }
}

/// Scale a point; integer coordinates round half away from zero, and z is kept.
/// Provided for the types that implement [`FromF64`]: `Point64` and `PointD`
/// Direct port from clipper.core.h Point::operator*(double)
impl<T> std::ops::Mul<f64> for Point<T>
where
    T: Copy + ToF64 + FromF64,
{
    type Output = Self;

    fn mul(self, scale: f64) -> Self {
        Self {
            x: T::from_f64(self.x.to_f64() * scale),
            y: T::from_f64(self.y.to_f64() * scale),
            #[cfg(feature = "using_z")]
            z: self.z,
        }
    }
}

/// C++ std::min: `a` unless `b < a`, so `a` on a tie or an unordered pair
#[inline]
fn std_min<T: PartialOrd>(a: T, b: T) -> T {
    if b < a {
        b
    } else {
        a
    }
}

/// C++ std::max: `a` unless `a < b`, so `a` on a tie or an unordered pair
#[inline]
fn std_max<T: PartialOrd>(a: T, b: T) -> T {
    if a < b {
        b
    } else {
        a
    }
}

/// Rectangle with generic numeric type
/// Direct port from clipper.core.h line 295
#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct Rect<T> {
    pub left: T,
    pub top: T,
    pub right: T,
    pub bottom: T,
}

impl<T> Rect<T>
where
    T: Num + Copy + PartialOrd,
{
    /// Create a new rectangle
    pub fn new(left: T, top: T, right: T, bottom: T) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    /// Create a rectangle, valid by default or invalid if specified
    /// Direct port from clipper.core.h line 307
    pub fn new_with_validity(is_valid: bool) -> Self
    where
        T: num_traits::Bounded,
    {
        if is_valid {
            Self {
                left: T::zero(),
                top: T::zero(),
                right: T::zero(),
                bottom: T::zero(),
            }
        } else {
            Self {
                left: T::max_value(),
                top: T::max_value(),
                right: T::min_value(),
                bottom: T::min_value(),
            }
        }
    }

    /// Create an invalid rectangle
    /// Direct port from clipper.core.h line 320
    pub fn invalid() -> Self
    where
        T: num_traits::Bounded,
    {
        Self {
            left: T::max_value(),
            top: T::max_value(),
            right: T::min_value(),
            bottom: T::min_value(),
        }
    }

    /// Get midpoint of rectangle
    /// Direct port from clipper.core.h line 336
    pub fn mid_point(&self) -> Point<T> {
        Point {
            x: (self.left + self.right) / (T::one() + T::one()),
            y: (self.top + self.bottom) / (T::one() + T::one()),
            #[cfg(feature = "using_z")]
            z: 0,
        }
    }

    /// Convert rectangle to path (clockwise from top-left)
    /// Direct port from clipper.core.h line 341
    pub fn as_path(&self) -> Path<T> {
        vec![
            Point::new(self.left, self.top),
            Point::new(self.right, self.top),
            Point::new(self.right, self.bottom),
            Point::new(self.left, self.bottom),
        ]
    }

    /// Check if point is contained within rectangle (exclusive bounds)
    /// Direct port from clipper.core.h line 352
    pub fn contains_point(&self, pt: &Point<T>) -> bool {
        pt.x > self.left && pt.x < self.right && pt.y > self.top && pt.y < self.bottom
    }

    /// Check if another rectangle is fully contained within this rectangle
    /// Direct port from clipper.core.h line 357
    pub fn contains_rect(&self, rec: &Rect<T>) -> bool {
        rec.left >= self.left
            && rec.right <= self.right
            && rec.top >= self.top
            && rec.bottom <= self.bottom
    }

    /// Check if this rectangle intersects with another
    /// Direct port from clipper.core.h line 372
    pub fn intersects(&self, rec: &Rect<T>) -> bool {
        std_max(self.left, rec.left) <= std_min(self.right, rec.right)
            && std_max(self.top, rec.top) <= std_min(self.bottom, rec.bottom)
    }

    /// Check if rectangle is valid (not using max sentinel values)
    /// Direct port from clipper.core.h line 329
    pub fn is_valid(&self) -> bool
    where
        T: num_traits::Bounded + PartialEq,
    {
        self.left != T::max_value()
    }

    /// Get width of rectangle
    pub fn width(&self) -> T {
        self.right - self.left
    }

    /// Get height of rectangle  
    pub fn height(&self) -> T {
        self.bottom - self.top
    }

    /// Set width, adjusting right edge
    pub fn set_width(&mut self, width: T) {
        self.right = self.left + width;
    }

    /// Set height, adjusting bottom edge
    pub fn set_height(&mut self, height: T) {
        self.bottom = self.top + height;
    }

    /// Check if rectangle is empty
    pub fn is_empty(&self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }
}

impl<T> Rect<T>
where
    T: Float + Copy,
{
    /// Scale rectangle by floating-point factor
    pub fn scale(&mut self, scale: T) {
        self.left = self.left * scale;
        self.top = self.top * scale;
        self.right = self.right * scale;
        self.bottom = self.bottom * scale;
    }
}

impl Rect<i64> {
    /// Scale in place; each side is multiplied in double and truncated
    /// Port from clipper.core.h Rect::Scale; named apart from the float rectangles'
    /// `scale`, which Rust does not let an integer rectangle share
    pub fn scale_by(&mut self, scale: f64) {
        *self = scale_rect(self, scale);
    }
}

// Implement PartialEq for Rect to match C++ operator==
// Direct port from clipper.core.h line 378
impl<T> PartialEq for Rect<T>
where
    T: PartialEq,
{
    fn eq(&self, other: &Self) -> bool {
        self.left == other.left
            && self.right == other.right
            && self.top == other.top
            && self.bottom == other.bottom
    }
}

// Implement += operator for Rect (union operation)
// Direct port from clipper.core.h line 383
impl<T> std::ops::AddAssign for Rect<T>
where
    T: Num + Copy + PartialOrd,
{
    fn add_assign(&mut self, other: Self) {
        self.left = std_min(self.left, other.left);
        self.top = std_min(self.top, other.top);
        self.right = std_max(self.right, other.right);
        self.bottom = std_max(self.bottom, other.bottom);
    }
}

// Implement + operator for Rect (union operation)
// Direct port from clipper.core.h line 392
impl<T> std::ops::Add for Rect<T>
where
    T: Num + Copy + PartialOrd,
{
    type Output = Self;

    fn add(self, other: Self) -> Self {
        let mut result = self;
        result += other;
        result
    }
}

// Type aliases matching C++ implementation
pub type Point64 = Point<i64>;
pub type PointD = Point<f64>;
pub type Rect64 = Rect<i64>;
pub type RectD = Rect<f64>;

/// Vector of points forming a path
pub type Path<T> = Vec<Point<T>>;
pub type Path64 = Path<i64>;
pub type PathD = Path<f64>;

/// Vector of paths
pub type Paths<T> = Vec<Path<T>>;
pub type Paths64 = Paths<i64>;
pub type PathsD = Paths<f64>;

/// Invalid point constants
// z is 0, not MAX: C++ constructs these via Point(x, y), which
// default-initializes z (and equality ignores z regardless).
pub const INVALID_POINT64: Point64 = Point64 {
    x: i64::MAX,
    y: i64::MAX,
    #[cfg(feature = "using_z")]
    z: 0,
};

pub const INVALID_POINTD: PointD = PointD {
    x: f64::MAX,
    y: f64::MAX,
    #[cfg(feature = "using_z")]
    z: 0,
};

/// An inverted rectangle, which `is_valid` rejects and any union replaces
/// Direct port from clipper.core.h InvalidRect64
pub const INVALID_RECT64: Rect64 = Rect64 {
    left: i64::MAX,
    top: i64::MAX,
    right: i64::MIN,
    bottom: i64::MIN,
};

/// Direct port from clipper.core.h InvalidRectD
pub const INVALID_RECTD: RectD = RectD {
    left: f64::MAX,
    top: f64::MAX,
    right: f64::MIN,
    bottom: f64::MIN,
};

/// Lossy Point64 -> PointD conversion (z preserved under `using_z`)
/// Direct port from clipper.core.h Point conversion constructor
impl From<&Point64> for PointD {
    fn from(value: &Point64) -> Self {
        Self {
            x: value.x as f64,
            y: value.y as f64,
            #[cfg(feature = "using_z")]
            z: value.z,
        }
    }
}

/// Rounding PointD -> Point64 conversion (z preserved under `using_z`)
/// Direct port from clipper.core.h Point conversion constructor, whose
/// Init() rounds float sources when the target type is integral
impl From<&PointD> for Point64 {
    fn from(value: &PointD) -> Self {
        Self {
            x: value.x.round() as i64,
            y: value.y.round() as i64,
            #[cfg(feature = "using_z")]
            z: value.z,
        }
    }
}

/// Calculate midpoint between two points
/// Direct port from clipper.core.h line 278
#[inline]
pub fn mid_point<T>(p1: Point<T>, p2: Point<T>) -> Point<T>
where
    T: Num + Copy,
{
    Point {
        x: (p1.x + p2.x) / (T::one() + T::one()),
        y: (p1.y + p2.y) / (T::one() + T::one()),
        #[cfg(feature = "using_z")]
        z: 0,
    }
}

/// Helper trait for converting to f64 - matching C++ `static_cast<double>` behavior
pub trait ToF64 {
    fn to_f64(self) -> f64;

    /// The exact value of an integer type, `None` for any other. [`transform_path`]
    /// and [`scale_rect`] treat a type as C++ treats an integral one when this is
    /// `Some`
    #[inline]
    fn integer_value(self) -> Option<i64>
    where
        Self: Sized,
    {
        None
    }

    /// `static_cast<double>(self - other)`: integers subtract before converting
    #[inline]
    fn sub_to_f64(self, other: Self) -> f64
    where
        Self: Sized,
    {
        self.to_f64() - other.to_f64()
    }

    /// `static_cast<double>(self + other)`: integers add before converting
    #[inline]
    fn add_to_f64(self, other: Self) -> f64
    where
        Self: Sized,
    {
        self.to_f64() + other.to_f64()
    }

    /// `self + other`, saturating for integers
    /// No C++ counterpart: C++ uses `+`, whose overflow is undefined
    #[inline]
    fn add_saturating(self, other: Self) -> Self
    where
        Self: Sized + std::ops::Add<Output = Self>,
    {
        self + other
    }

    /// `static_cast<double>(self * other)`: integers multiply before converting
    #[inline]
    fn mul_to_f64(self, other: Self) -> f64
    where
        Self: Sized,
    {
        self.to_f64() * other.to_f64()
    }
}

impl ToF64 for i64 {
    fn to_f64(self) -> f64 {
        self as f64
    }
    #[inline]
    fn integer_value(self) -> Option<i64> {
        Some(self)
    }
    // wrapping: what C++ does in practice on out-of-range coordinates
    #[inline]
    fn sub_to_f64(self, other: Self) -> f64 {
        self.wrapping_sub(other) as f64
    }
    #[inline]
    fn add_to_f64(self, other: Self) -> f64 {
        self.wrapping_add(other) as f64
    }
    // exact: the same as C++ wherever its integer product is defined
    #[inline]
    fn mul_to_f64(self, other: Self) -> f64 {
        (self as i128 * other as i128) as f64
    }
    #[inline]
    fn add_saturating(self, other: Self) -> Self {
        i64::saturating_add(self, other)
    }
}

impl ToF64 for i32 {
    fn to_f64(self) -> f64 {
        self as f64
    }
    #[inline]
    fn integer_value(self) -> Option<i64> {
        Some(i64::from(self))
    }
    // wrapping: what C++ does in practice on out-of-range coordinates
    #[inline]
    fn sub_to_f64(self, other: Self) -> f64 {
        self.wrapping_sub(other) as f64
    }
    #[inline]
    fn add_to_f64(self, other: Self) -> f64 {
        self.wrapping_add(other) as f64
    }
    // exact: the same as C++ wherever its integer product is defined
    #[inline]
    fn mul_to_f64(self, other: Self) -> f64 {
        (self as i64 * other as i64) as f64
    }
    #[inline]
    fn add_saturating(self, other: Self) -> Self {
        i32::saturating_add(self, other)
    }
}

impl ToF64 for f64 {
    fn to_f64(self) -> f64 {
        self
    }
}

impl ToF64 for f32 {
    fn to_f64(self) -> f64 {
        self as f64
    }
    #[inline]
    fn sub_to_f64(self, other: Self) -> f64 {
        (self - other) as f64
    }
    #[inline]
    fn add_to_f64(self, other: Self) -> f64 {
        (self + other) as f64
    }
    #[inline]
    fn mul_to_f64(self, other: Self) -> f64 {
        (self * other) as f64
    }
}

/// Calculate cross product of two vectors formed by three points  
/// Direct port from clipper.core.h line 810
#[inline]
pub fn cross_product_three_points<T>(pt1: Point<T>, pt2: Point<T>, pt3: Point<T>) -> f64
where
    T: Copy + ToF64,
{
    pt2.x.sub_to_f64(pt1.x) * pt3.y.sub_to_f64(pt2.y)
        - pt2.y.sub_to_f64(pt1.y) * pt3.x.sub_to_f64(pt2.x)
}

/// Calculate cross product of two vectors
/// Direct port from clipper.core.h line 816
#[inline]
pub fn cross_product_two_vectors<T>(vec1: Point<T>, vec2: Point<T>) -> f64
where
    T: Copy + ToF64,
{
    vec1.y.mul_to_f64(vec2.x) - vec2.y.mul_to_f64(vec1.x)
}

/// Calculate dot product of two vectors formed by three points
/// Direct port from clipper.core.h line 822
#[inline]
pub fn dot_product_three_points<T>(pt1: Point<T>, pt2: Point<T>, pt3: Point<T>) -> f64
where
    T: Copy + ToF64,
{
    pt2.x.sub_to_f64(pt1.x) * pt3.x.sub_to_f64(pt2.x)
        + pt2.y.sub_to_f64(pt1.y) * pt3.y.sub_to_f64(pt2.y)
}

/// Calculate dot product of two vectors
/// Direct port from clipper.core.h line 828
#[inline]
pub fn dot_product_two_vectors<T>(vec1: Point<T>, vec2: Point<T>) -> f64
where
    T: Copy + ToF64,
{
    vec1.x.mul_to_f64(vec2.x) + vec1.y.mul_to_f64(vec2.y)
}

/// Helper for returning -1, 0, or 1 based on sign
/// Direct port from clipper.core.h line 697  
#[inline]
pub fn tri_sign(x: i64) -> i32 {
    if x > 0 {
        1
    } else if x < 0 {
        -1
    } else {
        0
    }
}

/// 128-bit unsigned integer struct for high-precision multiplication
/// Direct port from clipper.core.h line 685
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UInt128Struct {
    pub lo: u64,
    pub hi: u64,
}

/// Multiply two 64-bit unsigned integers to get 128-bit result
/// Direct port from clipper.core.h line 690
#[inline]
pub fn multiply_u64(a: u64, b: u64) -> UInt128Struct {
    // Lambdas from C++: lo = x & 0xFFFFFFFF, hi = x >> 32
    let lo = |x: u64| -> u64 { x & 0xFFFFFFFF };
    let hi = |x: u64| -> u64 { x >> 32 };

    let x1 = lo(a) * lo(b);
    let x2 = hi(a) * lo(b) + hi(x1);
    let x3 = lo(a) * hi(b) + lo(x2);
    let lobits = lo(x3) << 32 | lo(x1);
    let hibits = hi(a) * hi(b) + hi(x2) + hi(x3);

    UInt128Struct {
        lo: lobits,
        hi: hibits,
    }
}

/// The signed 128-bit product a * b, split so that (hi, lo) pairs order like
/// the products
/// Direct port from clipper.core.h Int128Parts
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Int128Parts {
    pub hi: i64,
    pub lo: u64,
}

/// Multiply two signed 64-bit integers to get the 128-bit result
/// Port from clipper.core.h MultiplyInt64; unlike C++, it always uses i128
#[inline]
pub fn multiply_i64(a: i64, b: i64) -> Int128Parts {
    let p = a as i128 * b as i128;
    Int128Parts {
        hi: (p >> 64) as i64,
        lo: p as u64,
    }
}

/// Returns 1, 0 or -1 as a * b is greater than, equal to or less than c * d
/// Port from clipper.core.h CompareProducts; unlike C++, it always uses i128
#[inline]
pub fn compare_products(a: i64, b: i64, c: i64, d: i64) -> i32 {
    (a as i128 * b as i128).cmp(&(c as i128 * d as i128)) as i32
}

/// Check if products a*b and c*d are equal using exact 128-bit arithmetic
/// Direct port from clipper.core.h ProductsAreEqual
#[inline]
pub fn products_are_equal(a: i64, b: i64, c: i64, d: i64) -> bool {
    compare_products(a, b, c, d) == 0
}

/// Strip duplicate consecutive points from a path
/// Direct port from clipper.core.h line 658
#[inline]
pub fn strip_duplicates_path<T>(path: &mut Path<T>, is_closed_path: bool)
where
    T: PartialEq + Clone,
{
    // Use stable dedup to remove consecutive duplicates
    path.dedup();

    // For closed paths, also remove duplicates between last and first points
    if is_closed_path {
        while path.len() > 1 && path.last() == path.first() {
            path.pop();
        }
    }
}

/// Strip duplicate consecutive points from multiple paths
/// Direct port from clipper.core.h line 670
#[inline]
pub fn strip_duplicates_paths<T>(paths: &mut Paths<T>, is_closed_path: bool)
where
    T: PartialEq + Clone,
{
    for path in paths.iter_mut() {
        strip_duplicates_path(path, is_closed_path);
    }
}

/// Check if precision is within acceptable range and adjust if needed
/// Direct port from clipper.core.h line 682
#[inline]
pub fn check_precision_range(precision: &mut i32, error_code: &mut i32) {
    use constants::CLIPPER2_MAX_DEC_PRECISION;
    use errors::PRECISION_ERROR_I;

    if *precision >= -CLIPPER2_MAX_DEC_PRECISION && *precision <= CLIPPER2_MAX_DEC_PRECISION {
        return;
    }

    *error_code |= PRECISION_ERROR_I; // non-fatal error

    // In Rust, we return the error instead of calling DoError with exceptions
    // This matches the C++ behavior when exceptions are disabled

    *precision = if *precision > 0 {
        CLIPPER2_MAX_DEC_PRECISION
    } else {
        -CLIPPER2_MAX_DEC_PRECISION
    };
}

/// Check precision range without error code (convenience function)
/// Direct port from clipper.core.h line 691
#[inline]
pub fn check_precision_range_simple(precision: &mut i32) {
    let mut error_code = 0;
    check_precision_range(precision, &mut error_code);
}

/// Calculate the bounding rectangle of a path
/// Direct port from clipper.core.h line 432
#[inline]
pub fn get_bounds_path<T>(path: &Path<T>) -> Rect<T>
where
    T: Copy + PartialOrd + num_traits::Bounded + num_traits::Num,
{
    let mut xmin = T::max_value();
    let mut ymin = T::max_value();
    let mut xmax = T::min_value();
    let mut ymax = T::min_value();

    for p in path {
        if p.x < xmin {
            xmin = p.x;
        }
        if p.x > xmax {
            xmax = p.x;
        }
        if p.y < ymin {
            ymin = p.y;
        }
        if p.y > ymax {
            ymax = p.y;
        }
    }

    Rect::new(xmin, ymin, xmax, ymax)
}

/// Calculate the bounding rectangle of multiple paths
/// Direct port from clipper.core.h line 449
#[inline]
pub fn get_bounds_paths<T>(paths: &Paths<T>) -> Rect<T>
where
    T: Copy + PartialOrd + num_traits::Bounded + num_traits::Num,
{
    let mut xmin = T::max_value();
    let mut ymin = T::max_value();
    let mut xmax = T::min_value();
    let mut ymax = T::min_value();

    for path in paths {
        for p in path {
            if p.x < xmin {
                xmin = p.x;
            }
            if p.x > xmax {
                xmax = p.x;
            }
            if p.y < ymin {
                ymin = p.y;
            }
            if p.y > ymax {
                ymax = p.y;
            }
        }
    }

    Rect::new(xmin, ymin, xmax, ymax)
}

/// Calculate the bounding rectangle of a path, in another coordinate type, e.g.
/// `Rect64` from a `PathD` (truncating) or `RectD` from a `Path64`. As in C++, each
/// coordinate is compared with the bound in their common type and converted only when
/// it replaces it. NaN coordinates are ignored. A value that does not fit an `i64`
/// output saturates (undefined in C++).
///
/// The pairs are those of [`BoundsSource`]. C++ instantiates `GetBounds<T, T2>` for
/// any pair, under promotion rules that differ per pair; convert any other source
/// first, and use [`get_bounds_path`] for a rectangle of the path's own type
///
/// ```
/// use clipper2_rust::*;
/// let r: Rect64 = get_bounds_path_convert(&vec![PointD::new(1.9, -1.9)]);
/// assert_eq!((r.left, r.top, r.right, r.bottom), (1, -1, 1, -1));
/// ```
///
/// ```compile_fail,E0277
/// use clipper2_rust::*;
/// let r: Rect<i32> = get_bounds_path_convert(&vec![Point::new(1u32, 2u32)]);
/// ```
///
/// ```compile_fail,E0277
/// use clipper2_rust::*;
/// let r: Rect<f32> = get_bounds_path_convert(&vec![PointD::new(-1e-50, 1e-50)]);
/// ```
/// Direct port from clipper.core.h GetBounds<T, T2>(Path)
#[inline]
pub fn get_bounds_path_convert<T, T2>(path: &Path<T2>) -> Rect<T>
where
    T: Copy + PartialOrd + num_traits::Bounded + num_traits::Num,
    T2: BoundsSource<T>,
{
    bounds_converted(path.iter())
}

/// Calculate the bounding rectangle of multiple paths, in another coordinate type
/// (see [`get_bounds_path_convert`])
/// Direct port from clipper.core.h GetBounds<T, T2>(Paths)
#[inline]
pub fn get_bounds_paths_convert<T, T2>(paths: &Paths<T2>) -> Rect<T>
where
    T: Copy + PartialOrd + num_traits::Bounded + num_traits::Num,
    T2: BoundsSource<T>,
{
    bounds_converted(paths.iter().flatten())
}

/// A source coordinate type from which the converting bounds functions give a
/// rectangle of `T`: `i64`, `i32` and `f64` for `i64` bounds; `i64`, `i32`, `f64`
/// and `f32` for `f64` bounds. Sealed
pub trait BoundsSource<T>: bounds_pair::BoundsPair<T> {}

mod bounds_pair {
    /// C++ `v < bound`, `v > bound` and `static_cast<T>(v)`
    pub trait BoundsPair<T>: Copy {
        fn below(self, bound: T) -> bool;
        fn above(self, bound: T) -> bool;
        fn convert(self) -> T;
    }
}

/// `$common` is the type C++'s usual arithmetic conversions compare the pair in
macro_rules! bounds_source {
    ($bound:ty, $source:ty, $common:ty) => {
        impl bounds_pair::BoundsPair<$bound> for $source {
            #[inline]
            fn below(self, bound: $bound) -> bool {
                (self as $common) < (bound as $common)
            }
            #[inline]
            fn above(self, bound: $bound) -> bool {
                (self as $common) > (bound as $common)
            }
            #[inline]
            fn convert(self) -> $bound {
                self as $bound
            }
        }
        impl BoundsSource<$bound> for $source {}
    };
}

bounds_source!(i64, i64, i64);
bounds_source!(i64, i32, i64);
bounds_source!(i64, f64, f64);
bounds_source!(f64, i64, f64);
bounds_source!(f64, i32, f64);
bounds_source!(f64, f64, f64);
bounds_source!(f64, f32, f64);

/// The shared loop of C++ GetBounds<T, T2>
fn bounds_converted<'a, T, T2>(points: impl Iterator<Item = &'a Point<T2>>) -> Rect<T>
where
    T: Copy + PartialOrd + num_traits::Bounded + num_traits::Num,
    T2: BoundsSource<T> + 'a,
{
    let mut rec = Rect::new(
        T::max_value(),
        T::max_value(),
        T::min_value(),
        T::min_value(),
    );
    for p in points {
        if p.x.below(rec.left) {
            rec.left = p.x.convert();
        }
        if p.x.above(rec.right) {
            rec.right = p.x.convert();
        }
        if p.y.below(rec.top) {
            rec.top = p.y.convert();
        }
        if p.y.above(rec.bottom) {
            rec.bottom = p.y.convert();
        }
    }
    rec
}

/// Square a value (matches C++ `template<typename T> inline double Sqr(T val)`)
/// Direct port from clipper.core.h line 611
#[inline]
pub fn sqr<T>(val: T) -> f64
where
    T: ToF64,
{
    let d = val.to_f64();
    d * d
}

/// Calculate squared distance between two points
/// Direct port from clipper.core.h line 834
#[inline]
pub fn distance_sqr<T>(pt1: Point<T>, pt2: Point<T>) -> f64
where
    T: Copy + ToF64,
{
    sqr(pt1.x.sub_to_f64(pt2.x)) + sqr(pt1.y.sub_to_f64(pt2.y))
}

/// Calculate squared perpendicular distance from point to line
/// Same as [`perpendic_dist_from_line_sqrd`], the port of clipper.core.h PerpendicDistFromLineSqrd
#[inline]
pub fn perpendicular_distance_from_line_sqr<T>(
    pt: Point<T>,
    line1: Point<T>,
    line2: Point<T>,
) -> f64
where
    T: Copy + ToF64,
{
    perpendic_dist_from_line_sqrd(pt, line1, line2)
}

/// Calculate area of a polygon path using the shoelace formula
/// Direct port from clipper.core.h line 854
#[inline]
pub fn area<T>(path: &Path<T>) -> f64
where
    T: Copy + ToF64,
{
    let cnt = path.len();
    if cnt < 3 {
        return 0.0;
    }
    // vertices are taken in pairs, starting with the closing edge; the order of
    // the terms matters to the floating-point sum
    let term = |a: Point<T>, b: Point<T>| a.y.add_to_f64(b.y) * a.x.sub_to_f64(b.x);
    let mut result = 0.0;
    let mut prev = path[cnt - 1];
    for pair in path.chunks_exact(2) {
        result += term(prev, pair[0]);
        result += term(pair[0], pair[1]);
        prev = pair[1];
    }
    if cnt & 1 != 0 {
        result += term(prev, path[cnt - 1]);
    }
    result * 0.5
}

/// Calculate total area of multiple polygon paths
/// Direct port from clipper.core.h line 874
#[inline]
pub fn area_paths<T>(paths: &Paths<T>) -> f64
where
    T: Copy + ToF64,
{
    let mut total_area = 0.0;
    for path in paths {
        total_area += area(path);
    }
    total_area
}

/// Test if a polygon has positive orientation (counterclockwise)
/// Direct port from clipper.core.h line 886
#[inline]
pub fn is_positive<T>(poly: &Path<T>) -> bool
where
    T: Copy + ToF64,
{
    area(poly) >= 0.0
}

/// Get the location of a point relative to a rectangle
/// Returns false if the point is on the rectangle edge, true otherwise
/// Direct port from clipper.rectclip.cpp line 37
#[inline]
pub fn get_location(rec: &Rect64, pt: &Point64, loc: &mut Location) -> bool {
    if pt.x == rec.left && pt.y >= rec.top && pt.y <= rec.bottom {
        *loc = Location::Left;
        return false;
    } else if pt.x == rec.right && pt.y >= rec.top && pt.y <= rec.bottom {
        *loc = Location::Right;
        return false;
    } else if pt.y == rec.top && pt.x >= rec.left && pt.x <= rec.right {
        *loc = Location::Top;
        return false;
    } else if pt.y == rec.bottom && pt.x >= rec.left && pt.x <= rec.right {
        *loc = Location::Bottom;
        return false;
    } else if pt.x < rec.left {
        *loc = Location::Left;
    } else if pt.x > rec.right {
        *loc = Location::Right;
    } else if pt.y < rec.top {
        *loc = Location::Top;
    } else if pt.y > rec.bottom {
        *loc = Location::Bottom;
    } else {
        *loc = Location::Inside;
    }
    true
}

/// Check if a line segment between two points is horizontal
/// Returns true if both points have the same y-coordinate
/// Direct port from clipper.rectclip.cpp line 68
#[inline]
pub fn is_horizontal(pt1: &Point64, pt2: &Point64) -> bool {
    pt1.y == pt2.y
}

/// Result of point-in-polygon test
/// Direct port from clipper.core.h line 1046
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(C)]
pub enum PointInPolygonResult {
    IsOn,
    IsInside,
    IsOutside,
}

/// Calculate the intersection of two segments' lines, constrained to seg1, for Point64
/// Port from clipper.core.h GetLineIntersectPt; unlike C++, only for i64 coordinates
/// and without the CLIPPER2_HI_PRECISION variant
///
/// `true` means that the determinant computed in f64 is non-zero. This is not an exact
/// parallelism test: parallel lines can return `true`, and lines that are not parallel,
/// with a tiny determinant, can compute zero and return `false`. On `false`, `ip` is left
/// untouched, including its `z`.
///
/// The line parameter is clamped to seg1, but `ip` need not lie on seg2, even when nothing
/// was clamped. A clamped result is an exact copy of an end of seg1, including its `z`
/// under `using_z`. An interior crossing is computed in f64, then rounded. When both
/// segments are at least 8 long, it may snap to an end of either one that is no more than
/// a unit away from the rounded crossing in each coordinate and that an f64 test finds
/// within half a unit of the other's line. Rounding in that test can accept an end that is
/// slightly farther: seg1 from (-256, 0) to (1, 0) and seg2 from (2^60, 2^60) to
/// (-1024, -1024) cross at (0, 0), yet give (1, 0), about 0.71 from seg2's line. Under
/// `using_z` its `z` is 0, snapped or not.
/// Beyond 2^53 the f64 evaluation alone can move an interior crossing off seg1: by 1 for
/// a vertical seg1 at x = 2^53 + 1 crossing a horizontal seg2, and by 128 at
/// x = 2^60 + 128. Use a segment intersection predicate to test whether the segments meet.
///
/// Unlike C++, which takes the endpoints by reference, the four endpoints are values,
/// snapshotted at the call. A C++ call that passes an endpoint as the output, such as
/// `GetLineIntersectPt(a, b, c, d, a)`, lets the rounded crossing overwrite that end
/// before the snap reads it and can return a different point, so to compare results,
/// code ported from such a call needs a separate output in C++. Clipping never aliases.
#[inline]
pub fn get_line_intersect_pt(
    seg1a: Point64,
    seg1b: Point64,
    seg2a: Point64,
    seg2b: Point64,
    ip: &mut Point64,
) -> bool {
    // integer segments are evaluated from their bottom end, as the sweep does,
    // so that a shared edge rounds to the same point whichever way round it is
    // given
    let from_bottom = |a: Point64, b: Point64| {
        if b.y > a.y || (b.y == a.y && b.x < a.x) {
            (b, a)
        } else {
            (a, b)
        }
    };
    let (ln1a, ln1b) = from_bottom(seg1a, seg1b);
    let (ln2a, ln2b) = from_bottom(seg2a, seg2b);

    // https://en.wikipedia.org/wiki/Line%E2%80%93line_intersection
    let dx1 = ln1b.x.sub_to_f64(ln1a.x);
    let dy1 = ln1b.y.sub_to_f64(ln1a.y);
    let dx2 = ln2b.x.sub_to_f64(ln2a.x);
    let dy2 = ln2b.y.sub_to_f64(ln2a.y);

    let det = dy1 * dx2 - dy2 * dx1;
    if det == 0.0 {
        return false;
    }

    let t = (ln1a.x.sub_to_f64(ln2a.x) * dy2 - ln1a.y.sub_to_f64(ln2a.y) * dx2) / det;

    if t <= 0.0 {
        *ip = ln1a;
    } else if t >= 1.0 {
        *ip = ln1b;
    } else {
        // rounding rather than truncating toward zero keeps 'ip' within half a
        // unit, and rounding the absolute value resolves an exact tie the same
        // way for any segment
        ip.x = round_to_int64(ln1a.x as f64 + t * dx1);
        ip.y = round_to_int64(ln1a.y as f64 + t * dy1);

        // an end of one segment within half a unit of the other's line is the
        // crossing as nearly as rounding can place it, so a crossing rounded
        // beside it takes that end rather than leave near coincident edges a
        // vertex a unit away. A unit's move can reshape what short segments
        // bound, so they keep the rounded crossing
        let len1 = (dx1 * dx1 + dy1 * dy1).sqrt();
        let len2 = (dx2 * dx2 + dy2 * dy2).sqrt();
        const MIN_SNAP_LEN: f64 = 8.0;

        if len1 >= MIN_SNAP_LEN && len2 >= MIN_SNAP_LEN {
            let on_line = |pt: Point64, org: Point64, dx: f64, dy: f64, len: f64| {
                (dx * pt.y.sub_to_f64(org.y) - dy * pt.x.sub_to_f64(org.x)).abs() <= 0.5 * len
            };
            let ends = [ln1a, ln1b, ln2a, ln2b];
            let on_other = [
                on_line(ln1a, ln2a, dx2, dy2, len2),
                on_line(ln1b, ln2a, dx2, dy2, len2),
                on_line(ln2a, ln1a, dx1, dy1, len1),
                on_line(ln2b, ln1a, dx1, dy1, len1),
            ];
            let mut nearest = None;
            let mut nearest_dist = 3; // more than the largest distance a snap may cover

            for (end, on_other) in ends.into_iter().zip(on_other) {
                let ex = end.x.wrapping_sub(ip.x).unsigned_abs();
                let ey = end.y.wrapping_sub(ip.y).unsigned_abs();

                if on_other && ex <= 1 && ey <= 1 && ex + ey < nearest_dist {
                    nearest = Some(end);
                    nearest_dist = ex + ey;
                }
            }

            if let Some(end) = nearest {
                ip.x = end.x;
                ip.y = end.y;
            }
        }
        #[cfg(feature = "using_z")]
        {
            ip.z = 0;
        }
    }

    true
}

/// Calculate the intersection of two segments' lines, constrained to seg1, for PointD
/// Direct port from clipper.core.h GetLineIntersectPt (floating-point instantiation)
///
/// `false` means that the determinant computed in f64 compares equal to zero. This is not
/// an exact parallelism test: parallel lines can return `true`, and lines that are not
/// parallel, with a tiny determinant, can compute zero and return `false`. On `false`,
/// `ip` is left untouched, including its `z`. If intermediates overflow, the determinant
/// can be NaN, giving `true` with NaN coordinates even for finite segments that cross:
/// with h = 1e200, (0, 0)-(2h, 2h) and (0, h)-(2h, 1.5h) do. The description below
/// assumes finite intermediates.
///
/// The line parameter is clamped to the first segment, but `ip` need not lie on the
/// second, even when nothing was clamped. A clamped result is an exact copy of an end of
/// the first segment, including its `z` under `using_z`. An interior crossing is computed
/// in f64, so it is on the first segment only as nearly as that precision allows; under
/// `using_z` its `z` is 0.
#[inline]
pub fn get_line_intersect_pt_d(
    ln1a: PointD,
    ln1b: PointD,
    ln2a: PointD,
    ln2b: PointD,
    ip: &mut PointD,
) -> bool {
    // https://en.wikipedia.org/wiki/Line%E2%80%93line_intersection
    let dx1 = ln1b.x - ln1a.x;
    let dy1 = ln1b.y - ln1a.y;
    let dx2 = ln2b.x - ln2a.x;
    let dy2 = ln2b.y - ln2a.y;

    let det = dy1 * dx2 - dy2 * dx1;
    if det == 0.0 {
        return false;
    }
    let t = ((ln1a.x - ln2a.x) * dy2 - (ln1a.y - ln2a.y) * dx2) / det;
    if t <= 0.0 {
        *ip = ln1a;
    } else if t >= 1.0 {
        *ip = ln1b;
    } else {
        ip.x = ln1a.x + t * dx1;
        ip.y = ln1a.y + t * dy1;
        // C++ zeroes z only for computed (interpolated) intersections; the
        // endpoint-copy branches above keep the endpoint's z
        #[cfg(feature = "using_z")]
        {
            ip.z = 0;
        }
    }
    true
}

/// Port from clipper.core.h GetSegmentIntersectPt, the name before C++ 879e2e8; unlike
/// C++, which dropped it, kept as an alias of [`get_line_intersect_pt`]
#[deprecated(note = "renamed to get_line_intersect_pt as in C++ Clipper2")]
#[inline]
pub fn get_segment_intersect_pt(
    seg1a: Point64,
    seg1b: Point64,
    seg2a: Point64,
    seg2b: Point64,
    ip: &mut Point64,
) -> bool {
    get_line_intersect_pt(seg1a, seg1b, seg2a, seg2b, ip)
}

/// Port from clipper.core.h GetSegmentIntersectPt, the name before C++ 879e2e8; unlike
/// C++, which dropped it, kept as an alias of [`get_line_intersect_pt_d`]
#[deprecated(note = "renamed to get_line_intersect_pt_d as in C++ Clipper2")]
#[inline]
pub fn get_segment_intersect_pt_d(
    ln1a: PointD,
    ln1b: PointD,
    ln2a: PointD,
    ln2b: PointD,
    ip: &mut PointD,
) -> bool {
    get_line_intersect_pt_d(ln1a, ln1b, ln2a, ln2b, ip)
}

/// Test if three points are collinear (lie on the same straight line)
/// Direct port from clipper.core.h line 796 - simplified version for Point64
#[inline]
pub fn is_collinear(pt1: Point64, shared_pt: Point64, pt2: Point64) -> bool {
    let a = shared_pt.x - pt1.x;
    let b = pt2.y - shared_pt.y;
    let c = shared_pt.y - pt1.y;
    let d = pt2.x - shared_pt.x;

    // When checking for collinearity with very large coordinate values
    // ProductsAreEqual is more accurate than using CrossProduct
    products_are_equal(a, b, c, d)
}

/// Determine if a point is inside, on the boundary, or outside a polygon
/// Direct port from clipper.core.h line 1049 - simplified version for Point64
/// Uses the winding number algorithm with proper edge case handling
#[inline]
pub fn point_in_polygon(pt: Point64, polygon: &Path64) -> PointInPolygonResult {
    if polygon.len() < 3 {
        return PointInPolygonResult::IsOutside;
    }

    let mut val = 0i32;
    let mut first_idx = 0;

    // Find first vertex with different y coordinate than pt
    while first_idx < polygon.len() && polygon[first_idx].y == pt.y {
        first_idx += 1;
    }

    if first_idx == polygon.len() {
        // Not a proper polygon - all points have same y as test point
        return PointInPolygonResult::IsOutside;
    }

    let mut is_above = polygon[first_idx].y < pt.y;
    let starting_above = is_above;
    let mut curr_idx = (first_idx + 1) % polygon.len();
    let mut wrap_to_start = false;

    loop {
        // Handle wrapping around the polygon
        if curr_idx == polygon.len() {
            if wrap_to_start || first_idx == 0 {
                break;
            }
            wrap_to_start = true;
            curr_idx = 0;
        }

        // Skip vertices while moving in same direction relative to pt.y
        if is_above {
            while curr_idx != polygon.len()
                && (!wrap_to_start || curr_idx < first_idx)
                && polygon[curr_idx].y < pt.y
            {
                curr_idx += 1;
            }
            if curr_idx == polygon.len() || (wrap_to_start && curr_idx >= first_idx) {
                continue;
            }
        } else {
            while curr_idx != polygon.len()
                && (!wrap_to_start || curr_idx < first_idx)
                && polygon[curr_idx].y > pt.y
            {
                curr_idx += 1;
            }
            if curr_idx == polygon.len() || (wrap_to_start && curr_idx >= first_idx) {
                continue;
            }
        }

        let curr = &polygon[curr_idx];
        let prev_idx = if curr_idx == 0 {
            polygon.len() - 1
        } else {
            curr_idx - 1
        };
        let prev = &polygon[prev_idx];

        if curr.y == pt.y {
            if curr.x == pt.x || (curr.y == prev.y && ((pt.x < prev.x) != (pt.x < curr.x))) {
                return PointInPolygonResult::IsOn;
            }
            curr_idx += 1;
            if curr_idx == first_idx {
                break;
            }
            continue;
        }

        if pt.x < curr.x && pt.x < prev.x {
            // We're only interested in edges crossing on the left
        } else if pt.x > prev.x && pt.x > curr.x {
            val = 1 - val; // Toggle val
        } else {
            let d = cross_product_sign(*prev, *curr, pt);
            if d == 0 {
                return PointInPolygonResult::IsOn;
            }
            if (d < 0) == is_above {
                val = 1 - val;
            }
        }

        is_above = !is_above;
        curr_idx += 1;
    }

    // Final edge case check
    if is_above != starting_above {
        let curr_idx = if curr_idx >= polygon.len() {
            0
        } else {
            curr_idx
        };
        let prev_idx = if curr_idx == 0 {
            polygon.len() - 1
        } else {
            curr_idx - 1
        };
        let curr = &polygon[curr_idx];
        let prev = &polygon[prev_idx];
        let d = cross_product_sign(*prev, *curr, pt);
        if d == 0 {
            return PointInPolygonResult::IsOn;
        }
        if (d < 0) == is_above {
            val = 1 - val;
        }
    }

    if val == 0 {
        PointInPolygonResult::IsOutside
    } else {
        PointInPolygonResult::IsInside
    }
}

/// Get bounding rectangle for a single path - using existing implementation
/// Direct port from clipper.core.h line 432 (template function)
pub use get_bounds_path as get_bounds;

/// Trait for converting from f64 with appropriate rounding behavior
/// Matches C++ `Point<T>` constructor semantics: rounds for integral types, casts for float
pub trait FromF64: Copy {
    fn from_f64(val: f64) -> Self;
    fn is_integral() -> bool;

    /// `static_cast<T>` of an integer. This provided default converts through f64, so it
    /// is exact only up to a magnitude of 2^53; an integral implementation that needs
    /// exact i64 conversion must override it, as the built-in `i64` implementation does
    #[inline]
    fn from_int64(val: i64) -> Self {
        Self::from_f64(val as f64)
    }
}

impl FromF64 for i64 {
    #[inline]
    fn from_f64(val: f64) -> Self {
        val.round() as i64
    }
    #[inline]
    fn is_integral() -> bool {
        true
    }
    #[inline]
    fn from_int64(val: i64) -> Self {
        val
    }
}

impl FromF64 for f64 {
    #[inline]
    fn from_f64(val: f64) -> Self {
        val
    }
    #[inline]
    fn is_integral() -> bool {
        false
    }
}

/// Scale a rectangle with type conversion. Each side is multiplied in double; an
/// integer output truncates it for an integer source and rounds it half away from
/// zero for a floating-point source.
///
/// "Integer" holds for the built-in types. A custom source counts as one only if it
/// overrides [`ToF64::integer_value`], and a custom output only if its
/// [`FromF64::is_integral`] is true; otherwise nothing is truncated
/// Direct port from clipper.core.h ScaleRect
#[inline]
pub fn scale_rect<T1, T2>(rect: &Rect<T2>, scale: f64) -> Rect<T1>
where
    T1: Num + Copy + PartialOrd + FromF64,
    T2: Copy + ToF64,
{
    let side = |v: T2| {
        let scaled = v.to_f64() * scale;
        if T1::is_integral() && v.integer_value().is_some() {
            T1::from_f64(scaled.trunc())
        } else {
            T1::from_f64(scaled)
        }
    };
    Rect {
        left: side(rect.left),
        top: side(rect.top),
        right: side(rect.right),
        bottom: side(rect.bottom),
    }
}

/// Scale a path with type conversion and separate x/y scales
/// Direct port from clipper.core.h line 523
#[inline]
pub fn scale_path<T1, T2>(
    path: &Path<T2>,
    scale_x: f64,
    scale_y: f64,
    error_code: &mut i32,
) -> Path<T1>
where
    T1: Num + Copy + PartialOrd + FromF64,
    T2: Copy + ToF64,
{
    let mut sx = scale_x;
    let mut sy = scale_y;

    if sx == 0.0 || sy == 0.0 {
        *error_code |= errors::SCALE_ERROR_I;
        // if no exception, treat as non-fatal error
        if sx == 0.0 {
            sx = 1.0;
        }
        if sy == 0.0 {
            sy = 1.0;
        }
    }

    let mut result = Vec::with_capacity(path.len());
    for pt in path {
        result.push(Point {
            x: T1::from_f64(pt.x.to_f64() * sx),
            y: T1::from_f64(pt.y.to_f64() * sy),
            #[cfg(feature = "using_z")]
            z: pt.z,
        });
    }
    result
}

/// Scale a path with uniform scale
/// Direct port from clipper.core.h line 550
#[inline]
pub fn scale_path_uniform<T1, T2>(path: &Path<T2>, scale: f64, error_code: &mut i32) -> Path<T1>
where
    T1: Num + Copy + PartialOrd + FromF64,
    T2: Copy + ToF64,
{
    scale_path(path, scale, scale, error_code)
}

/// Scale multiple paths with type conversion and separate x/y scales
/// Includes range checking for integral output types. Floating-point input converted to an
/// integral output type must be finite: a NaN passes the range check, and while C++
/// converts it differently per platform, here it becomes 0. A floating-point output keeps
/// the NaN
/// Direct port from clipper.core.h line 557
#[inline]
pub fn scale_paths<T1, T2>(
    paths: &Paths<T2>,
    scale_x: f64,
    scale_y: f64,
    error_code: &mut i32,
) -> Paths<T1>
where
    T1: Num + Copy + PartialOrd + FromF64,
    T2: Copy + ToF64,
{
    // Range check for integral output types
    if T1::is_integral() {
        // Compute bounds using ToF64 trait
        let mut xmin = f64::MAX;
        let mut ymin = f64::MAX;
        let mut xmax = f64::MIN;
        let mut ymax = f64::MIN;
        for path in paths {
            for p in path {
                let x = p.x.to_f64();
                let y = p.y.to_f64();
                if x < xmin {
                    xmin = x;
                }
                if x > xmax {
                    xmax = x;
                }
                if y < ymin {
                    ymin = y;
                }
                if y > ymax {
                    ymax = y;
                }
            }
        }
        if (xmin * scale_x) < constants::MIN_COORD_D
            || (xmax * scale_x) > constants::MAX_COORD_D
            || (ymin * scale_y) < constants::MIN_COORD_D
            || (ymax * scale_y) > constants::MAX_COORD_D
        {
            *error_code |= errors::RANGE_ERROR_I;
            return Paths::new(); // empty path
        }
    }

    let mut result = Vec::with_capacity(paths.len());
    for path in paths {
        result.push(scale_path(path, scale_x, scale_y, error_code));
    }
    result
}

/// Scale multiple paths with uniform scale
/// Direct port from clipper.core.h line 584
#[inline]
pub fn scale_paths_uniform<T1, T2>(paths: &Paths<T2>, scale: f64, error_code: &mut i32) -> Paths<T1>
where
    T1: Num + Copy + PartialOrd + FromF64,
    T2: Copy + ToF64,
{
    scale_paths(paths, scale, scale, error_code)
}

/// Transform a path between types (no scaling, just type conversion). Integer to
/// integer is exact; floating point to integer rounds half away from zero.
///
/// Exactness holds for the built-in types. A custom coordinate type must override
/// [`ToF64::integer_value`] as a source and [`FromF64::from_int64`] as a target;
/// without them the value passes through `f64` and is exact only up to 2^53
/// Direct port from clipper.core.h TransformPath
#[inline]
pub fn transform_path<T1, T2>(path: &Path<T2>) -> Path<T1>
where
    T1: Num + Copy + FromF64,
    T2: Copy + ToF64,
{
    let convert = |v: T2| match v.integer_value() {
        Some(i) => T1::from_int64(i),
        None => T1::from_f64(v.to_f64()),
    };
    let mut result = Vec::with_capacity(path.len());
    for pt in path {
        result.push(Point {
            x: convert(pt.x),
            y: convert(pt.y),
            #[cfg(feature = "using_z")]
            z: pt.z,
        });
    }
    result
}

/// Transform multiple paths between types (no scaling, just type conversion)
/// Direct port from clipper.core.h line 601
#[inline]
pub fn transform_paths<T1, T2>(paths: &Paths<T2>) -> Paths<T1>
where
    T1: Num + Copy + FromF64,
    T2: Copy + ToF64,
{
    let mut result = Vec::with_capacity(paths.len());
    for path in paths {
        result.push(transform_path(path));
    }
    result
}

/// Check if two points are near each other within a distance threshold
/// Direct port from clipper.core.h line 616
#[inline]
pub fn near_equal<T>(p1: &Point<T>, p2: &Point<T>, max_dist_sqrd: f64) -> bool
where
    T: Copy + ToF64,
{
    sqr(p1.x.sub_to_f64(p2.x)) + sqr(p1.y.sub_to_f64(p2.y)) < max_dist_sqrd
}

/// Strip near-equal consecutive points from a path
/// Direct port from clipper.core.h line 623
#[inline]
pub fn strip_near_equal<T>(path: &Path<T>, max_dist_sqrd: f64, is_closed_path: bool) -> Path<T>
where
    T: Copy + ToF64 + PartialEq + Num,
{
    if path.is_empty() {
        return Path::new();
    }

    let mut result = Vec::with_capacity(path.len());
    let first_pt = path[0];
    let mut last_pt = first_pt;
    result.push(first_pt);

    for pt in path.iter().skip(1) {
        if !near_equal(pt, &last_pt, max_dist_sqrd) {
            last_pt = *pt;
            result.push(last_pt);
        }
    }

    if !is_closed_path {
        return result;
    }

    while result.len() > 1 && near_equal(result.last().unwrap(), &first_pt, max_dist_sqrd) {
        result.pop();
    }

    result
}

/// Strip near-equal consecutive points from multiple paths
/// Direct port from clipper.core.h line 647
#[inline]
pub fn strip_near_equal_paths<T>(
    paths: &Paths<T>,
    max_dist_sqrd: f64,
    is_closed_path: bool,
) -> Paths<T>
where
    T: Copy + ToF64 + PartialEq + Num,
{
    let mut result = Vec::with_capacity(paths.len());
    for path in paths {
        result.push(strip_near_equal(path, max_dist_sqrd, is_closed_path));
    }
    result
}

/// Translate a point by dx, dy
/// Direct port from clipper.core.h line 975
#[inline]
pub fn translate_point<T>(pt: &Point<T>, dx: f64, dy: f64) -> Point<T>
where
    T: Copy + ToF64 + FromF64 + Num,
{
    Point {
        x: T::from_f64(pt.x.to_f64() + dx),
        y: T::from_f64(pt.y.to_f64() + dy),
        #[cfg(feature = "using_z")]
        z: pt.z,
    }
}

/// Reflect a point about a pivot point
/// Direct port from clipper.core.h line 986
#[inline]
pub fn reflect_point<T>(pt: &Point<T>, pivot: &Point<T>) -> Point<T>
where
    T: Num + Copy,
{
    Point {
        x: pivot.x + (pivot.x - pt.x),
        y: pivot.y + (pivot.y - pt.y),
        #[cfg(feature = "using_z")]
        z: pt.z,
    }
}

/// Round half to even, as C++ std::nearbyint does under the default rounding
/// mode: infinities are returned unchanged and NaN stays NaN.
#[inline]
pub fn nearbyint_f64(x: f64) -> f64 {
    x.round_ties_even()
}

/// Round to the nearest integer, ties to even. For NaN, and a value that rounds outside
/// the i64 range, the result depends on the target:
/// - `i64::MIN` on x86-64 (the "integer indefinite" value of CVTSD2SI), on 32-bit x86
///   (the same value from x87 FISTP) and on wasm32 built without `nontrapping-fptoint`,
///   as C++ binaries built with Clang for each of these give;
/// - saturating, with NaN giving 0, on arm64 and on wasm32 with that feature, as Clang's
///   binaries give; arm64ec and MSVC's arm64 path convert with the same arm64
///   instructions (their binaries have not been run);
/// - on every other target the C++ cast has no defined result, and Rust saturates by
///   choice.
///
/// MSVC's 32-bit x86 conversion helper has not been run either.
///
/// Rust 1.77 (the minimum supported) and 1.78 do not report `nontrapping-fptoint` to
/// `cfg`, so a wasm32 build on them that enables the feature explicitly must also say so
/// to `cfg`, or it gets the `i64::MIN` result:
/// `RUSTFLAGS='-Ctarget-feature=+nontrapping-fptoint --cfg target_feature="nontrapping-fptoint"'`.
/// Rust 1.79 and later need only the `-Ctarget-feature` flag.
///
/// Port from clipper.core.h RoundToInt64; unlike C++, which honours the current
/// floating-point rounding mode, this requires the default floating-point
/// environment (round-to-nearest, ties-to-even; exceptions disabled) on every
/// entry and re-entry into Rust code, including returns from native callbacks,
/// on every target. On hard-float targets, calling into Rust with another mode
/// active (e.g. `FE_DOWNWARD` set by a native host) violates Rust's runtime
/// assumptions and is undefined behaviour per the
/// [Rust Reference](https://doc.rust-lang.org/nightly/reference/behavior-considered-undefined.html#r-undefined.runtime),
/// not merely unspecified rounding. Native hosts must restore `FE_TONEAREST`
/// first, and one that enabled floating-point exceptions must disable them again.
#[inline]
pub fn round_to_int64(val: f64) -> i64 {
    let rounded = val.round_ties_even();
    let indefinite = cfg!(any(
        target_arch = "x86_64",
        target_arch = "x86",
        all(
            target_arch = "wasm32",
            not(target_feature = "nontrapping-fptoint")
        )
    ));
    // NaN fails the comparison, and -2^63 is i64::MIN anyway
    if !indefinite || rounded.abs() < 9_223_372_036_854_775_808.0 {
        // a float cast saturates and takes NaN to 0
        rounded as i64
    } else {
        i64::MIN
    }
}

/// Get the sign of a value: -1, 0, or 1
/// Direct port from clipper.core.h line 996
#[inline]
pub fn get_sign<T>(val: &T) -> i32
where
    T: Num + PartialOrd,
{
    if val.is_zero() {
        0
    } else if *val > T::zero() {
        1
    } else {
        -1
    }
}

/// Get the sign of the cross product of vectors (pt1->pt2) and (pt2->pt3)
/// Port from clipper.core.h CrossProductSign; unlike C++, the differences are
/// formed in i128, so a difference may exceed the i64 range. The sign is exact
/// when both products of differences fit i128; full-range i64 coordinates can
/// produce products that do not
#[inline]
pub fn cross_product_sign(pt1: Point64, pt2: Point64, pt3: Point64) -> i32 {
    // The differences always fit i128; each product must fit it too
    let a = pt2.x as i128 - pt1.x as i128;
    let b = pt3.y as i128 - pt2.y as i128;
    let c = pt2.y as i128 - pt1.y as i128;
    let d = pt3.x as i128 - pt2.x as i128;

    let ab = a * b;
    let cd = c * d;

    if ab > cd {
        1
    } else if ab < cd {
        -1
    } else {
        0
    }
}

/// cross_product_sign for points whose pairwise coordinate differences fit i64,
/// which the caller must ensure: it subtracts in i64 and widens only to multiply
/// Direct port from clipper.core.h CrossProductSign
#[inline]
pub(crate) fn cross_product_sign_narrow(pt1: Point64, pt2: Point64, pt3: Point64) -> i32 {
    compare_products(pt2.x - pt1.x, pt3.y - pt2.y, pt2.y - pt1.y, pt3.x - pt2.x)
}

/// Check if two line segments intersect
/// Direct port from clipper.core.h line 1003 - parametric algorithm
#[inline]
pub fn segments_intersect(
    seg1a: Point64,
    seg1b: Point64,
    seg2a: Point64,
    seg2b: Point64,
    inclusive: bool,
) -> bool {
    let dy1 = (seg1b.y - seg1a.y) as f64;
    let dx1 = (seg1b.x - seg1a.x) as f64;
    let dy2 = (seg2b.y - seg2a.y) as f64;
    let dx2 = (seg2b.x - seg2a.x) as f64;
    let cp = dy1 * dx2 - dy2 * dx1;
    if cp == 0.0 {
        return false; // parallel segments
    }

    if inclusive {
        let t = (seg1a.x - seg2a.x) as f64 * dy2 - (seg1a.y - seg2a.y) as f64 * dx2;
        if t == 0.0 {
            return true;
        }
        if t > 0.0 {
            if cp < 0.0 || t > cp {
                return false;
            }
        } else if cp > 0.0 || t < cp {
            return false;
        }
        let t = (seg1a.x - seg2a.x) as f64 * dy1 - (seg1a.y - seg2a.y) as f64 * dx1;
        if t == 0.0 {
            return true;
        }
        if t > 0.0 {
            cp > 0.0 && t <= cp
        } else {
            cp < 0.0 && t >= cp
        }
    } else {
        let t = (seg1a.x - seg2a.x) as f64 * dy2 - (seg1a.y - seg2a.y) as f64 * dx2;
        if t == 0.0 {
            return false;
        }
        if t > 0.0 {
            if cp < 0.0 || t >= cp {
                return false;
            }
        } else if cp > 0.0 || t <= cp {
            return false;
        }
        let t = (seg1a.x - seg2a.x) as f64 * dy1 - (seg1a.y - seg2a.y) as f64 * dx1;
        if t == 0.0 {
            return false;
        }
        if t > 0.0 {
            cp > 0.0 && t < cp
        } else {
            cp < 0.0 && t > cp
        }
    }
}

/// Get the closest point on a segment to an off-segment point
/// Port from clipper.core.h GetClosestPointOnSegment; unlike C++ (undefined
/// there), an overflowing final integer add saturates
#[inline]
pub fn get_closest_point_on_segment<T>(off_pt: Point<T>, seg1: Point<T>, seg2: Point<T>) -> Point<T>
where
    T: Copy + ToF64 + FromF64 + Num + PartialEq,
{
    if seg1.x == seg2.x && seg1.y == seg2.y {
        return seg1;
    }
    let dx = seg2.x.sub_to_f64(seg1.x);
    let dy = seg2.y.sub_to_f64(seg1.y);
    let mut q = off_pt.x.sub_to_f64(seg1.x) * dx + off_pt.y.sub_to_f64(seg1.y) * dy;
    q /= sqr(dx) + sqr(dy);
    q = q.clamp(0.0, 1.0);
    if T::is_integral() {
        // C++ applies RoundToInt64 to q*dx and q*dy before adding to seg1. The add only
        // overflows for out-of-range input (undefined in C++)
        let rounded = |v: f64| T::from_int64(round_to_int64(v));
        Point {
            x: seg1.x.add_saturating(rounded(q * dx)),
            y: seg1.y.add_saturating(rounded(q * dy)),
            #[cfg(feature = "using_z")]
            z: 0,
        }
    } else {
        Point {
            x: T::from_f64(seg1.x.to_f64() + q * dx),
            y: T::from_f64(seg1.y.to_f64() + q * dy),
            #[cfg(feature = "using_z")]
            z: 0,
        }
    }
}

/// Perpendicular distance squared from a point to a line defined by two points
/// Direct port from clipper.core.h PerpendicDistFromLineSqrd (line 878)
/// Uses the formula: (Ax3 + By3 + C)^2 / (A^2 + B^2)
/// where A, B, C define the line equation
#[inline]
pub fn perpendic_dist_from_line_sqrd<T>(pt: Point<T>, line1: Point<T>, line2: Point<T>) -> f64
where
    T: Copy + ToF64,
{
    let a = pt.x.sub_to_f64(line1.x);
    let b = pt.y.sub_to_f64(line1.y);
    let c = line2.x.sub_to_f64(line1.x);
    let d = line2.y.sub_to_f64(line1.y);
    if c == 0.0 && d == 0.0 {
        return 0.0;
    }
    sqr(a * d - c * b) / (c * c + d * d)
}

/// Generate an elliptical path inscribed in a rectangle
/// Port from clipper.h `Ellipse(const Rect<T>&)`; unlike C++ (undefined there), the midpoint
/// and dimensions of a rect near the i64 limits don't overflow
pub fn ellipse_rect64(rect: &Rect64, steps: usize) -> Path64 {
    let (left, top) = (i128::from(rect.left), i128::from(rect.top));
    let (right, bottom) = (i128::from(rect.right), i128::from(rect.bottom));
    ellipse_point64(
        // a midpoint of two i64 values fits i64
        Point64::new(((left + right) / 2) as i64, ((top + bottom) / 2) as i64),
        (right - left) as f64 * 0.5,
        (bottom - top) as f64 * 0.5,
        steps,
    )
}

/// Generate an elliptical path inscribed in a rectangle
/// Direct port from clipper.core.h `Ellipse(const Rect<T>&)` overload
pub fn ellipse_rect_d(rect: &RectD, steps: usize) -> PathD {
    ellipse_point_d(
        rect.mid_point(),
        rect.width() * 0.5,
        rect.height() * 0.5,
        steps,
    )
}

/// The radii and step count of an ellipse, or None where there is no ellipse: for a radius
/// that is zero, negative or not finite (after substituting radius_x for a nonpositive
/// radius_y), or an automatic step count an int can't hold.
/// Port from clipper.h Ellipse; unlike C++, a helper, as the integer and double ellipses
/// are separate functions
fn ellipse_shape(radius_x: f64, radius_y: f64, steps: usize) -> Option<(f64, usize)> {
    let radius_y = if radius_y <= 0.0 { radius_x } else { radius_y };

    // as with a radius of zero, a radius that isn't finite gives no ellipse
    if !(radius_x > 0.0 && radius_x.is_finite() && radius_y.is_finite()) {
        return None;
    }

    if steps > 2 {
        return Some((radius_y, steps));
    }

    // a half unit of accuracy needs this many steps, and a circle needing more than an int
    // holds can't be built
    let needed = constants::PI * ((radius_x + radius_y) / 2.0).sqrt();
    // `needed` can't be NaN past the guard above, so this is C++'s `!(needed < limit)`
    if needed >= f64::from(i32::MAX) + 1.0 {
        return None;
    }

    // one step keeps a tiny radius's single point without dividing by zero
    Some((radius_y, (needed as usize).max(1)))
}

/// The offsets from the center, as factors of the radii, of an ellipse's points after
/// its first
/// Port from clipper.h Ellipse; unlike C++, an iterator
fn ellipse_unit_vectors(steps: usize) -> impl Iterator<Item = (f64, f64)> {
    let si = (2.0 * constants::PI / steps as f64).sin();
    let co = (2.0 * constants::PI / steps as f64).cos();
    std::iter::successors(Some((co, si)), move |&(dx, dy)| {
        Some((dx * co - dy * si, dy * co + dx * si))
    })
    .take(steps - 1)
}

/// Generate an elliptical path around a center point. A `radius_y` of zero or less
/// (-infinity included) falls back to `radius_x`, giving a circle. The path is empty for a
/// `radius_x` that is zero, negative or not finite, a `radius_y` that is NaN or +infinity,
/// an automatic step count (`steps <= 2`) past `i32::MAX`, and where a rounded coordinate
/// leaves the open range (-2^61, 2^61).
/// Direct port from clipper.h Ellipse (the Point64 instance)
pub fn ellipse_point64(center: Point64, radius_x: f64, radius_y: f64, steps: usize) -> Path64 {
    let Some((radius_y, steps)) = ellipse_shape(radius_x, radius_y, steps) else {
        return Path64::new();
    };

    // as for any Path64, a point must lie within the coordinate range
    let point = |x: f64, y: f64| {
        let limit = constants::MAX_COORD_D;
        let (x, y) = (x.round(), y.round());
        (x > -limit && x < limit && y > -limit && y < limit)
            .then(|| Point64::new(x as i64, y as i64))
    };

    let mut result = Path64::with_capacity(steps);
    // C++ passes center.y through double
    let Some(first) = point(center.x as f64 + radius_x, center.y as f64) else {
        return Path64::new();
    };
    result.push(first);
    for (dx, dy) in ellipse_unit_vectors(steps) {
        let Some(pt) = point(
            center.x as f64 + radius_x * dx,
            center.y as f64 + radius_y * dy,
        ) else {
            return Path64::new();
        };
        result.push(pt);
    }
    result
}

/// Generate an elliptical path around a center point (PointD version). A `radius_y` of
/// zero or less (-infinity included) falls back to `radius_x`, giving a circle. The path is
/// empty for a `radius_x` that is zero, negative or not finite, a `radius_y` that is NaN or
/// +infinity, and an automatic step count (`steps <= 2`) past `i32::MAX`.
/// Direct port from clipper.h Ellipse (the PointD instance)
pub fn ellipse_point_d(center: PointD, radius_x: f64, radius_y: f64, steps: usize) -> PathD {
    let Some((radius_y, steps)) = ellipse_shape(radius_x, radius_y, steps) else {
        return PathD::new();
    };

    let mut result = PathD::with_capacity(steps);
    result.push(PointD::new(center.x + radius_x, center.y));
    result.extend(
        ellipse_unit_vectors(steps)
            .map(|(dx, dy)| PointD::new(center.x + radius_x * dx, center.y + radius_y * dy)),
    );
    result
}

// Include tests from separate file
#[cfg(test)]
#[path = "core_tests.rs"]
mod tests;
