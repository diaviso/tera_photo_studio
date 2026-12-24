// Worker image d'essai. Entree : une commande par ligne. Sortie : entete de 20 octets puis donnees.
use essai_core::*; use std::io::{self,BufRead,Write}; use image::{ImageDecoder,ImageReader,DynamicImage,imageops::FilterType};
const L:u32=1600; const H:u32=1067;
fn charger(p:&str)->Result<Rendu,String>{let e=|x:&dyn std::fmt::Display|x.to_string();let mut r=ImageReader::open(p).map_err(|x|e(&x))?.with_guessed_format().map_err(|x|e(&x))?;let mut lim=image::Limits::default();lim.max_alloc=Some(2<<30);r.limits(lim);
 let mut d=r.into_decoder().map_err(|x|e(&x))?;let o=d.orientation().map_err(|x|e(&x))?;let mut i=DynamicImage::from_decoder(d).map_err(|x|e(&x))?;i.apply_orientation(o);
 let i=if i.width()>L||i.height()>H{i.resize(L,H,FilterType::Triangle)}else{i}.into_rgb32f();Ok(Rendu::new(i.width() as usize,i.height() as usize,i.into_raw().iter().map(|&v|dec(v)).collect()))}
fn trame(o:&mut impl Write,etat:u32,w:u32,h:u32,us:u32,d:&[u8])->io::Result<()>{let mut e=[0u8;20];for(i,v) in [etat,w,h,us,d.len() as u32].iter().enumerate(){e[i*4..i*4+4].copy_from_slice(&v.to_le_bytes())}o.write_all(&e)?;o.write_all(d)?;o.flush()}
fn main()->io::Result<()>{
 let mut r=Rendu::new(L as usize,H as usize,mire(L as usize,H as usize));let mut o=io::stdout().lock();
 for l in io::stdin().lock().lines(){let l=l?;let(c,a)=l.split_at(l.len().min(1));let a=a.trim();match c{
  "R"=>{let v:Vec<f32>=a.split(' ').filter_map(|x|x.parse().ok()).filter(|x:&f32|x.is_finite()).collect();if v.len()!=5{trame(&mut o,1,0,0,0,"reglages invalides".as_bytes())?;continue}
    let t=std::time::Instant::now();r.rendre(Reglages{ev:v[0].clamp(-5.,5.),temp:v[1].clamp(-1.,1.),contraste:v[2].clamp(-0.9,2.),sat:v[3].clamp(-1.,2.),nettete:v[4].clamp(0.,3.)});let us=t.elapsed().as_micros() as u32;trame(&mut o,0,r.w as u32,r.h as u32,us,&r.out)?}
  "O"=>match charger(a){Ok(n)=>{r=n;trame(&mut o,0,r.w as u32,r.h as u32,0,&[])?}Err(e)=>trame(&mut o,1,0,0,0,e.as_bytes())?},
  // sonde d'isolation : tente un acces et rapporte le refus ou la reussite (E5)
  "S"=>{let m=match a.split_once(' '){Some(("fichier",p))=>match std::fs::read(p){Ok(b)=>format!("LU {} octets",b.len()),Err(e)=>format!("REFUSE {e}")},Some(("ecrire",p))=>match std::fs::write(p,b"x"){Ok(_)=>"ECRIT".into(),Err(e)=>format!("REFUSE {e}")},
     Some(("reseau",p))=>match p.parse().map_err(|_|"adresse".to_string()).and_then(|x|std::net::TcpStream::connect_timeout(&x,std::time::Duration::from_secs(4)).map_err(|e|e.to_string())){Ok(_)=>"CONNECTE".into(),Err(e)=>format!("REFUSE {e}")},_=>"inconnu".into()};trame(&mut o,0,0,0,0,m.as_bytes())?}
  _=>trame(&mut o,1,0,0,0,b"commande inconnue")?}}Ok(())}
