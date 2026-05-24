//! Procedural model generation: initial shapes, rule attributes, GLB output.

use crate::error::{Error, Result};
use crate::util;
use cityengine_prt_sys as sys;
use core::ffi::c_char;
use core::ptr::{self, NonNull};
use std::ffi::CString;

/// Geometry for one initial shape: counter-clockwise polygons over flat XYZ
/// vertex coordinates. This is the parcel/lot footprint the rules build on.
#[derive(Debug, Clone)]
#[must_use]
pub struct InitialShape {
    vertices: Vec<f64>,
    indices: Vec<u32>,
    face_counts: Vec<u32>,
}

impl InitialShape {
    /// A single planar polygon from flat XYZ coordinates (`[x0, y0, z0, x1, ...]`),
    /// one counter-clockwise face over all vertices in order. Any trailing partial
    /// vertex (length not a multiple of 3) is dropped.
    pub fn polygon(vertices: impl Into<Vec<f64>>) -> Self {
        let mut vertices = vertices.into();
        let count = u32::try_from(vertices.len() / 3).unwrap_or(0);
        vertices.truncate(count as usize * 3);
        Self {
            vertices,
            indices: (0..count).collect(),
            face_counts: if count == 0 { Vec::new() } else { vec![count] },
        }
    }

    /// Indexed geometry: flat XYZ `vertices`, flat per-face `indices`, and the
    /// vertex count of each face.
    pub fn indexed(
        vertices: impl Into<Vec<f64>>,
        indices: impl Into<Vec<u32>>,
        face_counts: impl Into<Vec<u32>>,
    ) -> Self {
        Self {
            vertices: vertices.into(),
            indices: indices.into(),
            face_counts: face_counts.into(),
        }
    }
}

/// Rule-attribute overrides and metadata for one initial shape: the inputs the
/// CGA rules read (plot variables, zoning, height limits, etc.). CGA attributes
/// may be scalars or arrays.
#[derive(Debug, Clone, Default)]
#[must_use]
pub struct Attributes {
    name: Option<String>,
    seed: i32,
    start_rule: Option<String>,
    entries: Vec<(String, AttrValue)>,
}

#[derive(Debug, Clone)]
enum AttrValue {
    Bool(bool),
    Int(i32),
    Float(f64),
    String(String),
    BoolArray(Vec<bool>),
    IntArray(Vec<i32>),
    FloatArray(Vec<f64>),
    StringArray(Vec<String>),
}

impl Attributes {
    /// Start a new, empty attribute set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the shape name (the `initialShape.name` CGA attribute).
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Set the random seed.
    pub fn seed(mut self, seed: i32) -> Self {
        self.seed = seed;
        self
    }

    /// Override the start rule (otherwise the `@StartRule` is auto-detected).
    pub fn start_rule(mut self, rule: impl Into<String>) -> Self {
        self.start_rule = Some(rule.into());
        self
    }

    /// Set a boolean rule attribute.
    pub fn set_bool(mut self, key: impl Into<String>, value: bool) -> Self {
        self.entries.push((key.into(), AttrValue::Bool(value)));
        self
    }

    /// Set an integer rule attribute.
    pub fn set_int(mut self, key: impl Into<String>, value: i32) -> Self {
        self.entries.push((key.into(), AttrValue::Int(value)));
        self
    }

    /// Set a float rule attribute.
    pub fn set_float(mut self, key: impl Into<String>, value: f64) -> Self {
        self.entries.push((key.into(), AttrValue::Float(value)));
        self
    }

    /// Set a string rule attribute.
    pub fn set_string(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.entries
            .push((key.into(), AttrValue::String(value.into())));
        self
    }

    /// Set a boolean array rule attribute.
    pub fn set_bool_array(mut self, key: impl Into<String>, values: impl Into<Vec<bool>>) -> Self {
        self.entries
            .push((key.into(), AttrValue::BoolArray(values.into())));
        self
    }

    /// Set an integer array rule attribute.
    pub fn set_int_array(mut self, key: impl Into<String>, values: impl Into<Vec<i32>>) -> Self {
        self.entries
            .push((key.into(), AttrValue::IntArray(values.into())));
        self
    }

    /// Set a float array rule attribute.
    pub fn set_float_array(mut self, key: impl Into<String>, values: impl Into<Vec<f64>>) -> Self {
        self.entries
            .push((key.into(), AttrValue::FloatArray(values.into())));
        self
    }

    /// Set a string array rule attribute.
    pub fn set_string_array(
        mut self,
        key: impl Into<String>,
        values: impl Into<Vec<String>>,
    ) -> Self {
        self.entries
            .push((key.into(), AttrValue::StringArray(values.into())));
        self
    }

    /// Build a PRT `AttributeMap` from the entries, or `None` if there are none.
    fn build_map(&self) -> Result<Option<AttributeMap>> {
        if self.entries.is_empty() {
            return Ok(None);
        }
        let builder = AttributeMapBuilder::new()?;
        // PRT's builder is first-write-wins and rejects a repeated key, so set
        // each key once using its LAST value (a later override wins, as callers
        // expect).
        let mut seen = std::collections::HashSet::new();
        for (key, value) in self.entries.iter().rev() {
            if seen.insert(key.as_str()) {
                builder.set(key, value)?;
            }
        }
        builder.build().map(Some)
    }
}

/// A single initial shape to generate: its geometry plus the rule attributes
/// (plot variables) that drive it.
#[derive(Debug, Clone)]
#[must_use]
pub struct Shape {
    geometry: InitialShape,
    attributes: Attributes,
}

impl Shape {
    /// Pair a geometry with the rule attributes that drive it.
    pub fn new(geometry: InitialShape, attributes: Attributes) -> Self {
        Self {
            geometry,
            attributes,
        }
    }
}

/// Output format for [`Session::generate`](crate::Session::generate).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum OutputFormat {
    /// Binary glTF (GLB): geometry, normals, UVs, materials and embedded textures
    /// in one self-contained blob, ready for a glTF loader such as Bevy's.
    Glb,
}

impl OutputFormat {
    /// The PRT encoder id that produces this format.
    fn encoder_id(self) -> &'static str {
        match self {
            Self::Glb => "com.esri.prt.codecs.GLTFEncoder",
        }
    }
}

/// RAII wrapper over an `AttributeMapBuilder` handle.
struct AttributeMapBuilder {
    raw: NonNull<sys::PrtAttributeMapBuilder>,
}

impl AttributeMapBuilder {
    fn new() -> Result<Self> {
        let mut status = 0_i32;
        // SAFETY: `status` is a valid out-pointer.
        let raw = unsafe { sys::prt_attribute_map_builder_create(&mut status) };
        util::adopt(raw, status, |raw| Self { raw })
    }

    fn set(&self, key: &str, value: &AttrValue) -> Result<()> {
        let ckey = util::to_cstring(key)?;
        let b = self.raw.as_ptr();
        let k = ckey.as_ptr();
        // SAFETY: `b` is a live builder; `k` and the value pointers are valid for
        // the duration of each call, and the builder copies the data.
        unsafe {
            match value {
                AttrValue::Bool(v) => sys::prt_amb_set_bool(b, k, *v),
                AttrValue::Int(v) => sys::prt_amb_set_int(b, k, *v),
                AttrValue::Float(v) => sys::prt_amb_set_float(b, k, *v),
                AttrValue::String(s) => {
                    let cv = util::to_cstring(s)?;
                    sys::prt_amb_set_string(b, k, cv.as_ptr());
                }
                AttrValue::BoolArray(a) => sys::prt_amb_set_bool_array(b, k, a.as_ptr(), a.len()),
                AttrValue::IntArray(a) => sys::prt_amb_set_int_array(b, k, a.as_ptr(), a.len()),
                AttrValue::FloatArray(a) => sys::prt_amb_set_float_array(b, k, a.as_ptr(), a.len()),
                AttrValue::StringArray(a) => {
                    let cstrs = a
                        .iter()
                        .map(|s| util::to_cstring(s))
                        .collect::<Result<Vec<_>>>()?;
                    let ptrs: Vec<*const c_char> = cstrs.iter().map(|c| c.as_ptr()).collect();
                    sys::prt_amb_set_string_array(b, k, ptrs.as_ptr(), ptrs.len());
                }
            }
        }
        Ok(())
    }

    fn build(self) -> Result<AttributeMap> {
        let mut status = 0_i32;
        // SAFETY: `raw` is a live builder; `status` is a valid out-pointer.
        let raw = unsafe { sys::prt_attribute_map_build(self.raw.as_ptr(), &mut status) };
        util::adopt(raw, status, |raw| AttributeMap { raw })
    }
}

impl Drop for AttributeMapBuilder {
    fn drop(&mut self) {
        // SAFETY: `raw` came from `prt_attribute_map_builder_create`, destroyed once.
        unsafe { sys::prt_attribute_map_builder_destroy(self.raw.as_ptr()) };
    }
}

/// RAII wrapper over a built `AttributeMap` handle.
struct AttributeMap {
    raw: NonNull<sys::PrtAttributeMap>,
}

impl AttributeMap {
    fn as_ptr(&self) -> *const sys::PrtAttributeMap {
        self.raw.as_ptr()
    }
}

impl Drop for AttributeMap {
    fn drop(&mut self) {
        // SAFETY: `raw` came from `prt_attribute_map_build`, destroyed once.
        unsafe { sys::prt_attribute_map_destroy(self.raw.as_ptr()) };
    }
}

/// Convert an optional string into an optional `CString`, propagating errors.
fn opt_cstring(s: Option<&str>) -> Result<Option<CString>> {
    s.map(util::to_cstring).transpose()
}

/// Marshal the shapes and run `prt_generate`, returning the encoded bytes.
pub(crate) fn run(
    session: *mut sys::PrtSession,
    resolve_map: *const sys::PrtResolveMap,
    shapes: &[Shape],
    format: OutputFormat,
) -> Result<Vec<u8>> {
    if shapes.is_empty() {
        return Err(Error::InvalidInput("no shapes to generate"));
    }
    let encoder_id = util::to_cstring(format.encoder_id())?;

    // Build the per-shape attribute maps and metadata strings, keeping them alive
    // for the whole call (the PrtShapes below borrow them).
    let maps: Vec<Option<AttributeMap>> = shapes
        .iter()
        .map(|s| s.attributes.build_map())
        .collect::<Result<_>>()?;
    let names: Vec<Option<CString>> = shapes
        .iter()
        .map(|s| opt_cstring(s.attributes.name.as_deref()))
        .collect::<Result<_>>()?;
    let start_rules: Vec<Option<CString>> = shapes
        .iter()
        .map(|s| opt_cstring(s.attributes.start_rule.as_deref()))
        .collect::<Result<_>>()?;

    let prt_shapes: Vec<sys::PrtShape> = shapes
        .iter()
        .enumerate()
        .map(|(i, s)| sys::PrtShape {
            vertices: s.geometry.vertices.as_ptr(),
            vertex_count: s.geometry.vertices.len(),
            indices: s.geometry.indices.as_ptr(),
            index_count: s.geometry.indices.len(),
            face_counts: s.geometry.face_counts.as_ptr(),
            face_count: s.geometry.face_counts.len(),
            attributes: maps[i].as_ref().map_or(ptr::null(), AttributeMap::as_ptr),
            seed: s.attributes.seed,
            name: names[i].as_ref().map_or(ptr::null(), |c| c.as_ptr()),
            start_rule: start_rules[i].as_ref().map_or(ptr::null(), |c| c.as_ptr()),
        })
        .collect();

    let mut out_bytes: *mut u8 = ptr::null_mut();
    let mut out_len: usize = 0;
    let mut status = 0_i32;
    // SAFETY: `session`/`resolve_map` are live handles; `encoder_id` and the
    // PrtShapes' pointers (into `maps`, `names`, `start_rules` and the geometry
    // Vecs) all outlive this call; the out-pointers are valid.
    unsafe {
        sys::prt_generate(
            session,
            resolve_map,
            prt_shapes.as_ptr(),
            prt_shapes.len(),
            encoder_id.as_ptr(),
            &mut out_bytes,
            &mut out_len,
            &mut status,
        );
    }
    Error::check(status)?;
    Ok(util::take_bytes(out_bytes, out_len))
}
