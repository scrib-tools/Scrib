use std::sync::Arc;

use super::{Garment, GarmentFile, GarmentFileError, Paint, Wardrobe, bind, wear};
use crate::{HumanLook, HumanModel, HumanShape, Parts, evaluate, figure_model, sample};

fn model() -> HumanModel {
    let mut m = sample::made_up();
    m.add_parts(&Parts::framework().unwrap());
    m
}

/// A shirt: a third of its triangles plain, a third with each of two pictures.
fn shirt(model: &HumanModel) -> Garment {
    let mut out = Wardrobe::framework().unwrap().garment(model, "shirt").unwrap().unwrap();
    out.paints = ["cloth/front.dds", "cloth/back.dds"].map(|p| Paint { picture: p.to_owned(), double_sided: true, ..Paint::default() }).to_vec();
    out.painted = [None, Some(0), Some(1)].into_iter().cycle().take(out.triangles.len()).collect();
    out
}

#[test]
fn a_garment_comes_back_from_its_file_and_knows_its_body() {
    let model = model();
    let file = GarmentFile::new(&model, shirt(&model));
    let bytes = file.to_bytes().unwrap();
    let back = GarmentFile::from_bytes(&bytes).unwrap();
    assert_eq!(back, file);
    assert!(back.fits(&model));
    let mut fewer = model.clone();
    fewer.shapes.pop();
    assert!(back.fits(&fewer), "the same body with other shapes");
    let mut other = model.clone();
    other.positions[0][0] += 0.01;
    assert!(!back.fits(&other), "another body under the same name");
    assert!(matches!(GarmentFile::from_bytes(b"nothing"), Err(GarmentFileError::Magic)));
    let mut newer = bytes.clone();
    newer[8] = 200;
    assert!(matches!(GarmentFile::from_bytes(&newer), Err(GarmentFileError::Version { found: 200 })));
    // A triangle with a picture that is not there.
    let mut strange = shirt(&model);
    strange.painted[0] = Some(2);
    assert!(matches!(GarmentFile::from_bytes(&GarmentFile::new(&model, strange).to_bytes().unwrap()), Err(GarmentFileError::Garment(_))));
}

#[test]
fn each_picture_is_a_mesh_and_no_triangle_is_lost() {
    let model = model();
    let settings = Wardrobe::framework().unwrap().fit;
    let garment = Arc::new(shirt(&model));
    let person = evaluate(&model, &HumanShape::default());
    let worn = wear(&model, &person, &[Arc::new(bind(&model, &garment, &settings).unwrap())], &settings).unwrap();
    let (drawn, _) = figure_model(&model, &person, &HumanLook::framework().unwrap(), &worn).unwrap();
    let pictures: Vec<_> = drawn.materials.iter().filter(|m| m.name == "shirt").map(|m| (m.base_color_texture.as_deref(), m.double_sided)).collect();
    assert_eq!(pictures, [(None, false), (Some("cloth/front.dds"), true), (Some("cloth/back.dds"), true)]);
    let meshes: Vec<_> = drawn.meshes.iter().filter(|m| drawn.materials[m.material as usize].name == "shirt").collect();
    assert_eq!(meshes.iter().map(|m| m.indices.len()).sum::<usize>(), garment.triangles.len() * 3);
    for mesh in meshes {
        let count = mesh.positions.len();
        assert!(mesh.indices.iter().all(|&i| (i as usize) < count));
        assert_eq!((mesh.uvs.as_ref().unwrap().len(), mesh.skin.as_ref().unwrap().influences.len()), (count, count));
    }
}
