// E3 : aller-retour 16 bits TIFF/PNG avec profil ICC, et conversion de couleur. Code jetable.
use lcms2::*; use std::{fs::File,io::{BufReader,BufWriter}}; use tiff::{decoder::{Decoder,DecodingResult},encoder::{TiffEncoder,colortype::RGB16,Compression,DeflateLevel},tags::Tag};
type R<T>=Result<T,Box<dyn std::error::Error>>;
const W:u32=1024; const H:u32=1024;
fn prof(p:[(f64,f64);3],g:f64)->R<Profile>{ let w=CIExyY{x:0.3457,y:0.3585,Y:1.}; let c=|a:(f64,f64)|CIExyY{x:a.0,y:a.1,Y:1.}; let t=ToneCurve::new(g); Ok(Profile::new_rgb(&w,&CIExyYTRIPLE{Red:c(p[0]),Green:c(p[1]),Blue:c(p[2])},&[&t,&t,&t])?) }
fn rd_tiff(p:&str)->R<(Vec<u16>,Vec<u8>)>{ let mut d=Decoder::new(BufReader::new(File::open(p)?))?; let icc=d.get_tag_u8_vec(Tag::IccProfile).unwrap_or_default(); match d.read_image()? {DecodingResult::U16(v)=>Ok((v,icc)),_=>Err("pas 16 bits".into())} }
fn main()->R<()>{
    let dir=std::env::args().nth(1).ok_or("dossier")?;
    // les 65536 valeurs sur chaque canal, puis du pseudo-aleatoire
    let n=(W*H) as usize; let mut s=0x9E3779B97F4A7C15u64; let mut v=vec![0u16;n*3];
    for i in 0..n { for c in 0..3 { v[i*3+c]=if i<65536 {((i*[1,257,40503][c])&65535) as u16} else {s^=s<<13;s^=s>>7;s^=s<<17;(s>>32) as u16}; } }
    let pro=prof([(0.734699,0.265301),(0.159597,0.840403),(0.036598,0.000105)],1.8)?; let icc=pro.icc()?;
    for (nom,c) in [("brut",Compression::Uncompressed),("deflate",Compression::Deflate(DeflateLevel::Balanced)),("lzw",Compression::Lzw)] {
        let p=format!("{dir}/rs_{nom}.tif"); { let mut e=TiffEncoder::new(BufWriter::new(File::create(&p)?))?.with_compression(c); let mut im=e.new_image::<RGB16>(W,H)?; im.encoder().write_tag(Tag::IccProfile,&icc[..])?; im.write_data(&v)?; }
        let (r,i)=rd_tiff(&p)?; println!("TIFF {nom}: pixels identiques {} ; profil identique {}",r==v,i==icc);
    }
    { let p=format!("{dir}/rs.png"); let mut info=png::Info::with_size(W,H); info.bit_depth=png::BitDepth::Sixteen; info.color_type=png::ColorType::Rgb; info.icc_profile=Some(icc.clone().into());
      let be:Vec<u8>=v.iter().flat_map(|x|x.to_be_bytes()).collect(); { let mut w=png::Encoder::with_info(BufWriter::new(File::create(&p)?),info)?.write_header()?; w.write_image_data(&be)?; w.finish()?; }
      let mut r=png::Decoder::new(BufReader::new(File::open(&p)?)).read_info()?; let mut b=vec![0;r.output_buffer_size().ok_or("taille")?]; r.next_frame(&mut b)?; println!("PNG: pixels identiques {} ; profil identique {}",b==be,r.info().icc_profile.as_deref()==Some(&icc[..])); }
    // fichiers ecrits par Python : lecture independante
    let refv:Vec<u16>=std::fs::read(format!("{dir}/py_ref.raw"))?.chunks_exact(2).map(|b|u16::from_le_bytes([b[0],b[1]])).collect();
    for f in ["py_lzw_pred","py_tuiles","py_bigendian","py_bigtiff","py_planar"] { match rd_tiff(&format!("{dir}/{f}.tif")) {Ok((r,_))=>println!("lecture {f}: identique {}",r==refv),Err(e)=>println!("lecture {f}: ECHEC {e}")} }
    // espace de travail lineaire large en flottant, aller-retour
    let lin=prof([(0.708,0.292),(0.170,0.797),(0.131,0.046)],1.0)?;
    let a:Transform<[u16;3],[f32;3]>=Transform::new_flags(&pro,PixelFormat::RGB_16,&lin,PixelFormat::RGB_FLT,Intent::RelativeColorimetric,Flags::NO_CACHE|Flags::NO_OPTIMIZE)?.into_();
    let b:Transform<[f32;3],[u16;3]>=Transform::new_flags(&lin,PixelFormat::RGB_FLT,&pro,PixelFormat::RGB_16,Intent::RelativeColorimetric,Flags::NO_CACHE|Flags::NO_OPTIMIZE)?.into_();
    let px:&[[u16;3]]=unsafe{std::slice::from_raw_parts(v.as_ptr() as *const _,n)}; let mut f=vec![[0f32;3];n]; let mut o=vec![[0u16;3];n]; let t=std::time::Instant::now(); a.transform_pixels(px,&mut f); b.transform_pixels(&f,&mut o); let dt=t.elapsed();
    let mut mx=0i32; let mut diff=0u64; for (x,y) in px.iter().zip(&o) { for c in 0..3 { let d=(x[c] as i32-y[c] as i32).abs(); mx=mx.max(d); diff+=(d>0) as u64; } }
    println!("ProPhoto 16 bits -> lineaire flottant -> ProPhoto : ecart max {mx}/65535 ; valeurs modifiees {:.4} % ; {:.0} ms pour 1 Mpx",100.*diff as f64/(n*3) as f64,dt.as_secs_f64()*1e3);
    // ProPhoto -> sRGB flottant, pour comparaison avec un calcul matriciel independant
    let q:Transform<[u16;3],[f32;3]>=Transform::new_flags(&pro,PixelFormat::RGB_16,&Profile::new_srgb(),PixelFormat::RGB_FLT,Intent::RelativeColorimetric,Flags::NO_CACHE|Flags::NO_OPTIMIZE)?.into_(); q.transform_pixels(px,&mut f);
    // Adobe RGB (1998) et Display P3 : blanc D65, courbes officielles
    let w=CIExyY{x:0.3127,y:0.3290,Y:1.}; let c=|x:f64,y:f64|CIExyY{x,y,Y:1.}; let ga=ToneCurve::new(2.19921875); let gs=ToneCurve::new_parametric(4,&[2.4,1./1.055,0.055/1.055,1./12.92,0.04045])?;
    for (nom,pr) in [("adobe",Profile::new_rgb(&w,&CIExyYTRIPLE{Red:c(0.64,0.33),Green:c(0.21,0.71),Blue:c(0.15,0.06)},&[&ga,&ga,&ga])?),("p3",Profile::new_rgb(&w,&CIExyYTRIPLE{Red:c(0.68,0.32),Green:c(0.265,0.69),Blue:c(0.15,0.06)},&[&gs,&gs,&gs])?)] {
        let z:Transform<[u16;3],[f32;3]>=Transform::new_flags(&pr,PixelFormat::RGB_16,&Profile::new_srgb(),PixelFormat::RGB_FLT,Intent::RelativeColorimetric,Flags::NO_CACHE|Flags::NO_OPTIMIZE)?.into_(); let mut g=vec![[0f32;3];n]; z.transform_pixels(px,&mut g); std::fs::write(format!("{dir}/rs_{nom}.f32"),g.iter().flatten().flat_map(|x|x.to_le_bytes()).collect::<Vec<u8>>())?; }
    std::fs::write(format!("{dir}/rs_srgb.f32"),f.iter().flatten().flat_map(|x|x.to_le_bytes()).collect::<Vec<u8>>())?; std::fs::write(format!("{dir}/rs_src.u16"),v.iter().flat_map(|x|x.to_le_bytes()).collect::<Vec<u8>>())?; Ok(())
}
trait Into_<T>{fn into_(self)->T;} impl<T> Into_<T> for T{fn into_(self)->T{self}}
