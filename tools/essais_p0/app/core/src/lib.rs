// Rendu d'aperçu d'essai : exposition, temperature, contraste, saturation, nettete. Entree lineaire f32, sortie RGBA8 sRVB.
use std::thread;
#[derive(Clone,Copy,Debug,PartialEq)] pub struct Reglages{pub ev:f32,pub temp:f32,pub contraste:f32,pub sat:f32,pub nettete:f32}
pub fn enc(x:f32)->f32{if x<=0.0031308{x*12.92}else{1.055*x.powf(1./2.4)-0.055}}
pub fn dec(y:f32)->f32{if y<=0.04045{y/12.92}else{((y+0.055)/1.055).powf(2.4)}}
pub struct Rendu{pub w:usize,pub h:usize,src:Vec<f32>,a:Vec<f32>,b:Vec<f32>,pub out:Vec<u8>,lut:Vec<f32>,n:usize}
fn par<T:Send,F:Fn(usize,&mut [T])+Sync>(d:&mut [T],row:usize,n:usize,f:F){let h=d.len()/row;let c=h.div_ceil(n);thread::scope(|s|{for(i,ch) in d.chunks_mut(c*row).enumerate(){let f=&f;s.spawn(move||for(j,r) in ch.chunks_mut(row).enumerate(){f(i*c+j,r)});}})}
impl Rendu{
 pub fn new(w:usize,h:usize,src:Vec<f32>)->Self{assert_eq!(src.len(),w*h*3);let n=thread::available_parallelism().map_or(4,|v|v.get()).min(8);Self{w,h,src,a:vec![0.;w*h*3],b:vec![0.;w*h*3],out:vec![255;w*h*4],lut:(0..=8192).map(|i|enc(i as f32/8192.)).collect(),n}}
 pub fn rendre(&mut self,p:Reglages){
  let(w,h,n,row)=(self.w,self.h,self.n,self.w*3);let ev=2f32.powf(p.ev);let g=[ev*(1.+0.35*p.temp),ev,ev*(1.-0.35*p.temp)];
  let c=1.+p.contraste;let k0=0.18f32.powf(1.-c);let(src,lut)=(&self.src,&self.lut);let sat=1.+p.sat;
  // courbe de contraste autour du gris moyen, precalculee avec l'encodage sRVB
  let t:Vec<f32>=(0..=8192).map(|i|{let x=(i as f32/8192.).powi(2)*4.;let y=if p.contraste==0.{x}else{k0*x.powf(c)};enc(y.min(1.))}).collect();let _=lut;
  par(&mut self.a,row,n,|y,r|{let s=&src[y*row..(y+1)*row];for(o,i) in r.chunks_exact_mut(3).zip(s.chunks_exact(3)){
   let(x,y,z)=(i[0]*g[0],i[1]*g[1],i[2]*g[2]);let l=0.2126*x+0.7152*y+0.0722*z;let f=|v:f32|{let q=((l+(v-l)*sat).max(0.)*0.25).sqrt().min(1.)*8192.;let i=q as usize;let fr=q-i as f32;let a=t[i];a+(t[(i+1).min(8192)]-a)*fr};o[0]=f(x);o[1]=f(y);o[2]=f(z);}});
  if p.nettete>0.{let mut k=[0f32;9];for i in 0..9{let d=i as f32-4.;k[i]=(-d*d/(2.*1.44)).exp()}let s:f32=k.iter().sum();for v in &mut k{*v/=s}
   let a=&self.a;par(&mut self.b,row,n,|y,r|{let s=&a[y*row..(y+1)*row];for x in 0..w{for ch in 0..3{let mut v=0.;for i in 0..9{let xx=(x+i).saturating_sub(4).min(w-1);v+=k[i]*s[xx*3+ch]}r[x*3+ch]=v}}});
   let b=&self.b;let am=p.nettete;par(&mut self.out,w*4,n,|y,o|{let mut acc=vec![0f32;row];for i in 0..9{let yy=(y+i).saturating_sub(4).min(h-1);let s=&b[yy*row..(yy+1)*row];for(q,v) in acc.iter_mut().zip(s){*q+=k[i]*v}}
    let s=&a[y*row..(y+1)*row];for x in 0..w{for ch in 0..3{let v=s[x*3+ch];o[x*4+ch]=((v+am*(v-acc[x*3+ch])).clamp(0.,1.)*255.+0.5) as u8}}});
  }else{let a=&self.a;par(&mut self.out,w*4,n,|y,o|{let s=&a[y*row..(y+1)*row];for x in 0..w{for ch in 0..3{o[x*4+ch]=(s[x*3+ch]*255.+0.5) as u8}}});}
 }}
pub fn mire(w:usize,h:usize)->Vec<f32>{let mut z=1u32;let mut v=Vec::with_capacity(w*h*3);for y in 0..h{for x in 0..w{let(u,t)=(x as f32/w as f32,y as f32/h as f32);z^=z<<13;z^=z>>17;z^=z<<5;let g=(z as f32/u32::MAX as f32-0.5)*0.01;let q=((x/80+y/80)%2) as f32*0.06;v.extend([dec((0.15+0.7*u+q+g).clamp(0.,1.)),dec((0.2+0.6*t+q+g).clamp(0.,1.)),dec((0.75-0.5*u*t+q+g).clamp(0.,1.))]);}}v}
#[cfg(test)] mod tests{use super::*;
 #[test] fn neutre_exact(){let v:Vec<f32>=(0..256usize*3).map(|i|dec((i/3) as f32/255.)).collect();let mut r=Rendu::new(256,1,v);r.rendre(Reglages{ev:0.,temp:0.,contraste:0.,sat:0.,nettete:0.});for i in 0..256{assert_eq!(r.out[i*4] as usize,i)}}
 #[test] fn exposition_eclaircit(){let mut r=Rendu::new(64,64,mire(64,64));let p=Reglages{ev:0.,temp:0.,contraste:0.,sat:0.,nettete:0.3};r.rendre(p);let a:u64=r.out.iter().map(|&x|x as u64).sum();r.rendre(Reglages{ev:1.,..p});assert!(r.out.iter().map(|&x|x as u64).sum::<u64>()>a)}}
