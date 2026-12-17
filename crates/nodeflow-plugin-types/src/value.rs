use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// A value travelling along a typed edge between nodes.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Value {
    Image(ImageData),
    Number(f64),
    String(String),
    Bool(bool),
    Color(Color),
    Rect(Rect),
    Point(Point),
    Frame(CoordinateFrame),
    Match(TemplateMatch),
    Affine([f64; 6]),
    Array(Arc<Vec<Value>>),
}

impl Value {
    pub fn array(items: impl IntoIterator<Item = Value>) -> Self {
        Self::Array(Arc::new(items.into_iter().collect()))
    }

    pub fn points(items: Vec<Point>) -> Self {
        Self::array(items.into_iter().map(Self::Point))
    }

    pub fn matches(items: Vec<TemplateMatch>) -> Self {
        Self::array(items.into_iter().map(Self::Match))
    }

    pub fn numbers(items: Vec<f64>) -> Self {
        Self::array(items.into_iter().map(Self::Number))
    }

    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Self::Array(items) => Some(items),
            _ => None,
        }
    }

    /// The port type this value may be connected to.
    pub fn port_type(&self) -> PortType {
        match self {
            Value::Image(_) => PortType::Image,
            Value::Number(_) => PortType::Number,
            Value::String(_) => PortType::String,
            Value::Bool(_) => PortType::Bool,
            Value::Color(_) => PortType::Color,
            Value::Rect(_) => PortType::Rect,
            Value::Point(_) => PortType::Point,
            Value::Frame(_) => PortType::Frame,
            Value::Match(_) => PortType::Match,
            Value::Affine(_) => PortType::Affine,
            Value::Array(_) => PortType::Array,
        }
    }
}

impl<'de> Deserialize<'de> for Value {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Older state strings and plugin payloads used untagged elements in
        // these three list variants. Canonical values always use Array.
        #[derive(Deserialize)]
        #[serde(tag = "type", content = "value", rename_all = "snake_case")]
        enum WireValue {
            Image(ImageData),
            Number(f64),
            String(String),
            Bool(bool),
            Color(Color),
            Rect(Rect),
            Point(Point),
            Frame(CoordinateFrame),
            Match(TemplateMatch),
            Affine([f64; 6]),
            Array(Arc<Vec<Value>>),
            TemplateMatches(Vec<TemplateMatch>),
            Points(Vec<Point>),
            Numbers(Vec<f64>),
        }

        Ok(match WireValue::deserialize(deserializer)? {
            WireValue::Image(value) => Self::Image(value),
            WireValue::Number(value) => Self::Number(value),
            WireValue::String(value) => Self::String(value),
            WireValue::Bool(value) => Self::Bool(value),
            WireValue::Color(value) => Self::Color(value),
            WireValue::Rect(value) => Self::Rect(value),
            WireValue::Point(value) => Self::Point(value),
            WireValue::Frame(value) => Self::Frame(value),
            WireValue::Match(value) => Self::Match(value),
            WireValue::Affine(value) => Self::Affine(value),
            WireValue::Array(value) => Self::Array(value),
            WireValue::TemplateMatches(items) => Self::matches(items),
            WireValue::Points(items) => Self::points(items),
            WireValue::Numbers(items) => Self::numbers(items),
        })
    }
}

/// Raw RGBA8 image payload.
///
/// The image nodes convert to/from the image crate at the boundary. Storing
/// raw bytes here keeps the graph engine free of image-codec dependencies.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImageData {
    pub width: u32,
    pub height: u32,
    /// Number of channels per pixel (always 4 in the default backend).
    pub channels: u8,
    /// Shared row-major RGBA bytes; cloning a graph value does not copy pixels.
    pub data: Arc<Vec<u8>>,
}

impl PartialEq for ImageData {
    fn eq(&self, other: &Self) -> bool {
        self.width == other.width
            && self.height == other.height
            && self.channels == other.channels
            && self.data == other.data
    }
}

impl ImageData {
    pub fn new(width: u32, height: u32, channels: u8, data: Vec<u8>) -> Self {
        Self {
            width,
            height,
            channels,
            data: Arc::new(data),
        }
    }

    pub fn pixel_count(&self) -> usize {
        self.width as usize * self.height as usize
    }
}

#[derive(Clone, Copy, Debug, Hash, Serialize, Deserialize, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub fn to_array(self) -> [u8; 4] {
        [self.r, self.g, self.b, self.a]
    }
}

#[derive(Clone, Copy, Debug, Hash, Serialize, Deserialize, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, Hash, Serialize, Deserialize, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct CoordinateFrame {
    pub origin: Point,
    /// Rotation angle in degrees, clockwise positive in image coordinates.
    pub angle: f64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct TemplateMatch {
    pub rect: Rect,
    /// Rotation angle in degrees. The current OpenCV matcher keeps this at 0;
    /// later rotation-invariant matchers can populate it.
    pub angle: f64,
    pub score: f64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum PortType {
    /// A structural boundary accepts concrete values of any type.
    Any,
    Image,
    Number,
    String,
    Bool,
    Color,
    Rect,
    Point,
    Frame,
    Match,
    Affine,
    #[serde(alias = "template_matches", alias = "points", alias = "numbers")]
    Array,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum PortDirection {
    Input,
    Output,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PortSpec {
    pub name: String,
    pub direction: PortDirection,
    pub port_type: PortType,
    /// Optional inputs do not need to be connected.
    #[serde(default)]
    pub optional: bool,
}

impl PortSpec {
    pub fn input(name: impl Into<String>, port_type: PortType) -> Self {
        Self {
            name: name.into(),
            direction: PortDirection::Input,
            port_type,
            optional: false,
        }
    }

    pub fn input_optional(name: impl Into<String>, port_type: PortType) -> Self {
        Self {
            name: name.into(),
            direction: PortDirection::Input,
            port_type,
            optional: true,
        }
    }

    pub fn output(name: impl Into<String>, port_type: PortType) -> Self {
        Self {
            name: name.into(),
            direction: PortDirection::Output,
            port_type,
            optional: false,
        }
    }
}
