// E4 : catalogue Windows ML par son interface C, depuis un programme non empaquete, puis meme modele sur chaque puce. Code jetable.
use std::{ffi::{c_char,c_void,CStr,CString},time::Instant}; use libloading::{Library,Symbol}; use ort::{session::Session,value::Tensor,memory::DeviceType}; use ndarray::Array4;
type H=*mut c_void; type R<T>=Result<T,Box<dyn std::error::Error>>;
#[repr(C)] struct Info{name:*const c_char,version:*const c_char,famille:*const c_char,lib:*const c_char,racine:*const c_char,etat:i32,certif:i32}
unsafe fn t(p:*const c_char)->String{if p.is_null(){String::new()}else{CStr::from_ptr(p).to_string_lossy().into_owned()}}
unsafe extern "system" fn cb(_:H,i:*const Info,c:*mut c_void)->i32{let i=&*i;(*(c as *mut Vec<(String,String,String,i32,i32)>)).push((t(i.name),t(i.version),t(i.lib),i.etat,i.certif));1}
#[link(name="ole32")] extern "system"{fn CoInitializeEx(r:*mut c_void,f:u32)->i32;}
fn main()->R<()>{unsafe{
    let a:Vec<String>=std::env::args().collect(); let modele=&a[1]; let voulus:Vec<&String>=a.iter().skip(2).collect(); let dir=std::env::current_exe()?.parent().unwrap().to_path_buf();
    CoInitializeEx(std::ptr::null_mut(),0); let l=Library::new(dir.join("Microsoft.Windows.AI.MachineLearning.dll"))?; let mut cat:H=std::ptr::null_mut();
    let creer:Symbol<unsafe extern "system" fn(*mut H)->i32>=l.get(b"WinMLEpCatalogCreate")?; let hc=creer(&mut cat); println!("catalogue Windows ML : 0x{:08X}",hc as u32);
    let enumere:Symbol<unsafe extern "system" fn(H,unsafe extern "system" fn(H,*const Info,*mut c_void)->i32,*mut c_void)->i32>=l.get(b"WinMLEpCatalogEnumProviders")?;
    let cherche:Symbol<unsafe extern "system" fn(H,*const c_char,*const c_char,*mut H)->i32>=l.get(b"WinMLEpCatalogFindProvider")?; let prepare:Symbol<unsafe extern "system" fn(H)->i32>=l.get(b"WinMLEpEnsureReady")?;
    let mut v:Vec<(String,String,String,i32,i32)>=vec![]; if hc>=0 {println!("liste : 0x{:08X}",enumere(cat,cb,&mut v as *mut _ as *mut c_void) as u32);}
    for (n,ver,_,e,c) in &v { println!("catalogue : {n} {ver} etat={} certifie={c}",["pret","a preparer","absent"].get(*e as usize).unwrap_or(&"?")); }
    for n in voulus.iter().filter(|v|!v.contains('=')) { let c=CString::new(n.as_str())?; let mut ep:H=std::ptr::null_mut(); let h=cherche(cat,c.as_ptr(),std::ptr::null(),&mut ep); if h<0||ep.is_null(){println!("{n} : introuvable 0x{:08X}",h as u32);continue} let t=Instant::now(); let h=prepare(ep); println!("{n} : preparation 0x{:08X} en {:.1} s",h as u32,t.elapsed().as_secs_f32()); }
    let mut w:Vec<(String,String,String,i32,i32)>=vec![]; if hc>=0 {enumere(cat,cb,&mut w as *mut _ as *mut c_void);}
    println!("reseau : {}",match std::net::TcpStream::connect_timeout(&"1.1.1.1:443".parse()?,std::time::Duration::from_secs(3)){Ok(_)=>"CONNECTE".to_string(),Err(e)=>format!("REFUSE {:?}",e.raw_os_error())});
    let env=ort::init_from(dir.join("onnxruntime.dll")).map_err(|e|e.to_string())?.build()?;
    for (n,ver,lib,_,_) in w.iter().filter(|x|!x.2.is_empty()&&voulus.iter().any(|v|**v==x.0)) { match env.register_ep_library(n.clone(),lib) {Ok(_)=>println!("enregistre {n} {ver}"),Err(e)=>println!("{n} refuse : {e}")} }
    for v in voulus.iter().filter(|v|v.contains('=')) { let (n,l)=v.split_once('=').unwrap(); match env.register_ep_library(n,l) {Ok(_)=>println!("enregistre {n}"),Err(e)=>println!("{n} refuse : {e}")} }
    for d in env.devices() { let h=d.hardware_device(); println!("puce : {} | {} {:?} id {:x}",d.ep()?,h.vendor()?,h.ty(),h.id()); }
    let mut s=7u32; let x=Array4::from_shape_fn((1,3,256,256),|(_,c,y,x)|{s^=s<<13;s^=s>>17;s^=s<<5; (0.5+0.35*((x as f32/19.).sin()*(y as f32/23.+c as f32).cos())+0.05*(s as f32/u32::MAX as f32-0.5)).clamp(0.,1.)});
    let mut refr:Option<Vec<f32>>=None; let mut cibles=vec![("CPUExecutionProvider".to_string(),"".to_string(),DeviceType::CPU)];
    for d in env.devices() { let h=d.hardware_device(); let k=(d.ep()?.to_string(),h.vendor()?.to_string(),h.ty()); if k.0!="CPUExecutionProvider" && !cibles.contains(&k) {cibles.push(k)} }
    for (n,_,l,e,_) in &w { if !l.is_empty(){println!("chemin {n} etat {e} {l}")} }
    for (ep,vend,ty) in cibles.into_iter().filter(|c|c.0!="DmlExecutionProvider") { let r=(||->R<()>{
        let ds:Vec<_>=env.devices().filter(|d|{let h=d.hardware_device();d.ep().unwrap()==ep&&(vend.is_empty()||h.vendor().unwrap()==vend)&&h.ty()==ty}).take(1).collect();
        let t0=Instant::now(); let mut se=Session::builder(&env)?.with_devices(ds,None).map_err(|e|e.to_string())?.commit_from_file(modele)?; let tc=t0.elapsed().as_secs_f32();
        let mut tm=vec![]; let mut o=vec![]; for _ in 0..12 { let i=Tensor::from_array(x.clone())?; let t1=Instant::now(); let r=se.run(ort::inputs![i])?; let (_,d)=r[0].try_extract_tensor::<f32>()?; tm.push(t1.elapsed().as_secs_f32()*1e3); o=d.to_vec(); }
        let pr=tm[0]; let mut q=tm[2..].to_vec(); q.sort_by(|a,b|a.total_cmp(b));
        let c=match &refr {None=>"reference".to_string(),Some(r)=>{let m=r.iter().zip(&o).map(|(a,b)|(a-b).abs()).fold(0f32,f32::max);let e=r.iter().zip(&o).map(|(a,b)|((a-b) as f64).powi(2)).sum::<f64>()/o.len() as f64;format!("ecart max {:.2}/255, PSNR {:.1} dB",m*255.,-10.*e.log10())}};
        println!("RESULTAT {ep} {vend} {ty:?} : chargement {tc:.1} s, premier {pr:.0} ms, ensuite {:.1} ms ; {c}",q[q.len()/2]); if refr.is_none(){refr=Some(o)} Ok(()) })(); if let Err(e)=r {println!("RESULTAT {ep} {vend} {ty:?} : ECHEC {e}")} }
    Ok(()) }}
