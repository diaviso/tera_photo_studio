import numpy as np,tifffile,sys,cv2,io
from PIL import Image,ImageCms
d=sys.argv[1]; v=np.fromfile(f'{d}/rs_src.u16','<u2').reshape(1024,1024,3)
for n in('brut','deflate','lzw'):
    with tifffile.TiffFile(f'{d}/rs_{n}.tif') as t: p=t.pages[0]; icc=p.tags[34675].value; print('relu par Python TIFF',n,np.array_equal(p.asarray(),v),'profil',ImageCms.getProfileDescription(ImageCms.ImageCmsProfile(io.BytesIO(icc))).strip()[:40] or 'lisible')
print('relu par Python PNG',np.array_equal(cv2.imread(f'{d}/rs.png',cv2.IMREAD_UNCHANGED)[...,::-1],v))
def M(p,w):
    P=np.array([[x/y,1,(1-x-y)/y] for x,y in p]).T; W=np.array([w[0]/w[1],1,(1-w[0]-w[1])/w[1]]); return P*np.linalg.solve(P,W)
D50=(.3457,.3585); D65=(.3127,.3290); B=np.array([[.8951,.2664,-.1614],[-.7502,1.7135,.0367],[.0389,-.0685,1.0296]]); X=lambda w:np.array([w[0]/w[1],1,(1-w[0]-w[1])/w[1]])
A=np.linalg.inv(B)@np.diag((B@X(D65))/(B@X(D50)))@B; T=np.linalg.inv(M([(.64,.33),(.30,.60),(.15,.06)],D65))@A@M([(.734699,.265301),(.159597,.840403),(.036598,.000105)],D50)
l=((v/65535.)**1.8).reshape(-1,3)@T.T; g=((l>=0)&(l<=1)).all(1); s=np.where(l<=.0031308,l*12.92,1.055*np.maximum(l,1e-9)**(1/2.4)-.055); r=np.fromfile(f'{d}/rs_srgb.f32','<f4').reshape(-1,3); e=np.abs(s-r)[g]*255
print(f'ProPhoto vers sRGB contre calcul independant : {g.sum()} couleurs, ecart max {e.max():.3f} et moyen {e.mean():.4f} sur 255')

sr=M([(.64,.33),(.30,.60),(.15,.06)],D65); dec=lambda y:np.where(y<=.04045,y/12.92,((y+.055)/1.055)**2.4)
def lab(l): X=l@sr.T/np.array([.3127/.3290,1,(1-.3127-.3290)/.3290]); f=np.where(X>216/24389,np.cbrt(X),(24389/27*X+16)/116); return np.stack([116*f[:,1]-16,500*(f[:,0]-f[:,1]),200*(f[:,1]-f[:,2])],1)
for n,p,t in(('adobe',[(.64,.33),(.21,.71),(.15,.06)],lambda y:y**2.19921875),('p3',[(.68,.32),(.265,.69),(.15,.06)],dec)):
    l=t(v/65535.).reshape(-1,3)@(np.linalg.inv(sr)@M(p,D65)).T; g=((l>=0)&(l<=1)).all(1); r=np.fromfile(f'{d}/rs_{n}.f32','<f4').reshape(-1,3); dE=np.sqrt(((lab(l[g])-lab(dec(np.clip(r[g],0,1).astype(float))))**2).sum(1)); print(f'{n} vers sRGB : {g.sum()} couleurs, delta E 1976 max {dE.max():.3f}, moyen {dE.mean():.4f} ; hors sRGB {100*(1-g.mean()):.0f} %, valeurs non bornees conservees {bool((r<0).any() and (r>1).any())}')
