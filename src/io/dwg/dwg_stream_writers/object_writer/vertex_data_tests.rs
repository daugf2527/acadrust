use super::*;
use crate::io::dwg::dwg_document_builder::DwgDocumentBuilder;
use crate::io::dwg::dwg_stream_readers::object_reader::DwgObjectReader;
use crate::{CadDocument, DxfVersion};
use std::collections::HashMap;

fn records(doc: &CadDocument) -> (Vec<u8>, HashMap<u64, i64>) {
    let (data, offsets, _, _) = DwgObjectWriter::new(doc).unwrap().write();
    (
        data,
        offsets
            .into_iter()
            .map(|(h, o)| (h, i64::from(o)))
            .collect(),
    )
}

use crate::xdata::{ExtendedDataRecord, XDataValue};

fn fixture(version: DxfVersion) -> (CadDocument, Handle, Handle, Handle) {
    let mut doc = CadDocument::with_version(version);
    let end = doc.allocate_handle();
    let vertex = doc.allocate_handle();
    let mut path = Polyline2D::new();
    path.add_vertex(Vertex2D::new(Vector3::ZERO));
    path.add_vertex(Vertex2D::new(Vector3::UNIT_X));
    path.vertices[0].handle = vertex;
    path.seqend_handle = Some(end);
    let owner = doc.add_entity(EntityType::Polyline2D(path)).unwrap();
    let mut hatch = crate::entities::Hatch::solid();
    hatch.is_associative = true;
    let mut path = crate::entities::BoundaryPath::new();
    path.boundary_handles.push(end);
    hatch.paths.push(path);
    let hatch_id = doc.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap();
    let (mut bytes, mut offsets) = records(&doc);
    // Supply independent child records through the common entity encoder.
    let mut child = DwgObjectWriter::new(&doc).unwrap();
    let mut header = EntityCommon::new();
    header.owner_handle = owner;
    header.handle = end;
    header.reactors.push(hatch_id);
    header.linetype = "Continuous".into();
    child.entity_preamble(common::OBJ_SEQEND, &header);
    child.register_object(end);
    header.handle = vertex;
    header.reactors.clear();
    header.linetype = "ByLayer".into();
    let mut rec = ExtendedDataRecord::new("ACAD");
    rec.add_value(XDataValue::String(String::new()));
    rec.add_value(XDataValue::Real(5.0));
    header.extended_data.add_record(rec);
    child.entity_preamble(common::OBJ_VERTEX_2D, &header);
    child.writer.write_byte(0);
    child.writer.write_3bit_double(Vector3::ZERO);
    for _ in 0..3 {
        child.writer.write_bit_double(0.0);
    }
    if child.version.r2010_plus() {
        child.writer.write_bit_long(0);
    }
    child.writer.write_bit_double(0.0);
    child.register_object(vertex);
    for &(h, offset) in child.handle_map() {
        offsets.insert(h, bytes.len() as i64 + i64::from(offset));
    }
    bytes.extend_from_slice(child.output());
    let objects = DwgObjectReader::new(bytes, version, offsets).unwrap();
    let mut read = CadDocument::with_version(version);
    read.dwg_source_version = Some(version);
    let result = DwgDocumentBuilder::new(objects).build_with_stats(&mut read);
    assert_eq!(result.skipped_records, 0);
    (read, owner, vertex, end)
}

fn inspect(doc: &CadDocument, handle: Handle) -> (usize, u8) {
    let (bytes, offsets) = records(doc);
    let pos = offsets[&handle.value()];
    let raw = DwgObjectReader::new(bytes, doc.version, offsets).unwrap();
    let (kind, mut bits) = raw.read_record_at(pos as usize).unwrap();
    let header = raw.read_common_entity_data(&mut bits, kind);
    assert_eq!(header.common.handle, handle.value());
    (header.common.eed_raw.len(), header.linetype_flags)
}

#[test]
fn folded_vertex_keeps_its_own_application_payload() {
    for version in [
        DxfVersion::AC1021,
        DxfVersion::AC1024,
        DxfVersion::AC1027,
        DxfVersion::AC1032,
    ] {
        let (doc, owner, vertex, _) = fixture(version);
        let EntityType::Polyline2D(path) = doc.get_entity(owner).unwrap() else {
            panic!()
        };
        assert_eq!(inspect(&doc, path.vertices[1].handle).0, 0);
        assert_eq!(inspect(&doc, vertex).0, 1);
        let data = doc
            .object_xdata(vertex)
            .unwrap()
            .get_record("ACAD")
            .unwrap();
        assert_eq!(
            data.values,
            [XDataValue::String(String::new()), XDataValue::Real(5.0)]
        );
    }
}

#[test]
fn folded_sequence_end_keeps_its_explicit_linetype() {
    let (doc, _, _, end) = fixture(DxfVersion::AC1021);
    assert_eq!(inspect(&doc, end).1, 2);
}

#[test]
fn reused_child_handles_do_not_transfer_data_between_owners() {
    let (mut doc, owner, vertex, end) = fixture(DxfVersion::AC1021);
    let EntityType::Polyline2D(path) = doc.get_entity_mut(owner).unwrap() else {
        panic!()
    };
    path.vertices[0].handle = Handle::NULL;
    path.seqend_handle = None;
    let mut other = Polyline2D::new();
    other.add_vertex(Vertex2D::new(Vector3::UNIT_Y));
    other.add_vertex(Vertex2D::new(Vector3::UNIT_X));
    other.vertices[0].handle = vertex;
    other.seqend_handle = Some(end);
    doc.add_entity(EntityType::Polyline2D(other)).unwrap();
    assert_eq!(inspect(&doc, vertex).0, 0);
    assert_eq!(inspect(&doc, end).1, 0);
}

#[test]
fn hatch_source_can_be_a_folded_sequence_end() {
    let (mut doc, owner, _, end) = fixture(DxfVersion::AC1021);
    let hatch = doc
        .entities()
        .find(|e| matches!(e, EntityType::Hatch(_)))
        .unwrap()
        .common()
        .handle;
    let round_trip = |d: &CadDocument| {
        let bytes = crate::DwgWriter::write_to_vec(d).unwrap();
        crate::DwgReader::from_stream(std::io::Cursor::new(bytes))
            .read()
            .unwrap()
    };
    let saved = round_trip(&doc);
    let Some(EntityType::Hatch(h)) = saved.get_entity(hatch) else {
        panic!()
    };
    assert!(h.is_associative);
    assert_eq!(h.paths[0].boundary_handles, [end]);
    let (bytes, offsets) = records(&saved);
    let pos = offsets[&end.value()];
    let raw = DwgObjectReader::new(bytes, saved.version, offsets).unwrap();
    let (kind, mut bits) = raw.read_record_at(pos as usize).unwrap();
    assert_eq!(
        raw.read_common_entity_data(&mut bits, kind).reactors,
        [hatch.value()]
    );
    doc.remove_entity(owner).unwrap();
    let saved = round_trip(&doc);
    let Some(EntityType::Hatch(h)) = saved.get_entity(hatch) else {
        panic!()
    };
    assert!(!h.is_associative);
    assert!(h.paths[0].boundary_handles.is_empty());
}
