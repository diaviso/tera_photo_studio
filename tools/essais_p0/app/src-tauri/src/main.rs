#![windows_subsystem="windows"]
use std::{io::{Read,Write},process::{Child,Command,Stdio},sync::Mutex,os::windows::process::CommandExt}; use tauri::{ipc::Response,Manager,State}; use tauri_plugin_dialog::DialogExt;
struct Worker{p:Child}
impl Worker{fn lancer()->Result<Self,String>{let e=std::env::current_exe().map_err(|e|e.to_string())?.with_file_name("tp-image-worker.exe");Command::new(e).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(0x08000000).spawn().map(|p|Worker{p}).map_err(|e|format!("moteur image introuvable : {e}"))}
 fn appel(&mut self,l:&str)->Result<Vec<u8>,String>{if l.contains(['\n','\r']){return Err("commande refusee".into())}let x=|e:std::io::Error|format!("moteur image arrete : {e}");let i=self.p.stdin.as_mut().ok_or("entree")?;i.write_all(l.as_bytes()).map_err(x)?;i.write_all(b"\n").map_err(x)?;i.flush().map_err(x)?;
  let o=self.p.stdout.as_mut().ok_or("sortie")?;let mut h=[0u8;20];o.read_exact(&mut h).map_err(x)?;let n=u32::from_le_bytes([h[16],h[17],h[18],h[19]]) as usize;if n>64<<20{return Err("reponse trop grande".into())}let mut v=vec![0u8;20+n];v[..20].copy_from_slice(&h);o.read_exact(&mut v[20..]).map_err(x)?;
  if h[0]!=0{return Err(String::from_utf8_lossy(&v[20..]).into_owned())}Ok(v)}}
impl Drop for Worker{fn drop(&mut self){let _=self.p.kill();}}
struct Etat(Mutex<Option<Worker>>,Mutex<usize>);
const TAILLE:usize=16<<20;
fn appel(e:&Etat,l:&str)->Result<Vec<u8>,String>{let mut g=e.0.lock().map_err(|_|"verrou")?;if g.is_none(){*g=Some(Worker::lancer()?)}let r=g.as_mut().unwrap().appel(l);if matches!(&r,Err(m) if m.starts_with("moteur image arrete")){*g=None}r}
// partage : les pixels passent par la memoire partagee de WebView2, seul l'entete revient par messages
#[tauri::command(async)] fn apercu(ev:f32,temp:f32,contraste:f32,sat:f32,nettete:f32,partage:bool,etat:State<Etat>)->Result<Response,String>{let t=std::time::Instant::now();let mut v=appel(&etat,&format!("R {ev} {temp} {contraste} {sat} {nettete}"))?;
 if partage{let g=etat.1.lock().map_err(|_|"verrou")?;let n=v.len()-20;if *g==0||n>TAILLE{return Err("memoire partagee indisponible".into())}unsafe{std::ptr::copy_nonoverlapping(v.as_ptr().add(20),*g as *mut u8,n)};v.truncate(20)}
 let us=t.elapsed().as_micros() as u32;v[..4].copy_from_slice(&us.to_le_bytes());Ok(Response::new(v))}
#[tauri::command] fn memoire(w:tauri::WebviewWindow,etat:State<Etat>)->Result<(),String>{use webview2_com::Microsoft::Web::WebView2::Win32::*;use windows::core::{Interface,HSTRING};let(tx,rx)=std::sync::mpsc::channel();let deja=*etat.1.lock().map_err(|_|"verrou")?!=0;if deja{return Err("deja creee".into())}
 w.with_webview(move|v|{let r=(||->windows::core::Result<usize>{unsafe{let b=v.environment().cast::<ICoreWebView2Environment12>()?.CreateSharedBuffer(TAILLE as u64)?;let mut p=std::ptr::null_mut();b.Buffer(&mut p)?;v.controller().CoreWebView2()?.cast::<ICoreWebView2_17>()?.PostSharedBufferToScript(&b,COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_ONLY,&HSTRING::from("{}"))?;std::mem::forget(b);Ok(p as usize)}})();let _=tx.send(r.map_err(|e|e.to_string()));}).map_err(|e|e.to_string())?;
 let p=rx.recv().map_err(|e|e.to_string())??;*etat.1.lock().map_err(|_|"verrou")?=p;Ok(())}
#[tauri::command(async)] fn ouvrir(app:tauri::AppHandle,etat:State<Etat>)->Result<Option<String>,String>{let Some(f)=app.dialog().file().add_filter("Photos (JPEG, PNG, TIFF)",&["jpg","jpeg","png","tif","tiff"]).blocking_pick_file() else{return Ok(None)};let p=f.into_path().map_err(|e|e.to_string())?;
 // le moteur recoit une copie de travail, jamais l'original
 let d=app.path().app_local_data_dir().map_err(|e|e.to_string())?.join("travail");std::fs::create_dir_all(&d).map_err(|e|e.to_string())?;let c=d.join("copie.bin");std::fs::copy(&p,&c).map_err(|e|format!("lecture impossible : {e}"))?;let r=appel(&etat,&format!("O {}",c.display()));let _=std::fs::remove_file(&c);r?;Ok(p.file_name().map(|n|n.to_string_lossy().into_owned()))}
fn main(){tauri::Builder::default().plugin(tauri_plugin_dialog::init()).manage(Etat(Mutex::new(None),Mutex::new(0))).invoke_handler(tauri::generate_handler![apercu,ouvrir,memoire]).run(tauri::generate_context!()).expect("demarrage impossible")}
