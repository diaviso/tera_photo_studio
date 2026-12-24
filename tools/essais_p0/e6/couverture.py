import cv2,numpy as np,onnxruntime as ort,glob,os,json,sys
ort.set_default_logger_severity(3); R=os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
Y=ort.InferenceSession(f'{R}/modeles/yolox.onnx',providers=['CPUExecutionProvider'])
G=[];ST=[]
for s in(8,16,32):
    n=640//s; g=np.stack(np.meshgrid(np.arange(n),np.arange(n)),-1).reshape(-1,2); G.append(g); ST.append(np.full((len(g),1),s))
G=np.concatenate(G);ST=np.concatenate(ST)
def persons(im,th):
    h,w=im.shape[:2]; r=min(640/h,640/w); c=np.full((640,640,3),114,np.float32); q=cv2.resize(im,(int(w*r),int(h*r))); c[:q.shape[0],:q.shape[1]]=q
    best=None
    for inp in (c,c[...,::-1]):
        p=Y.run(None,{'images':np.ascontiguousarray(inp.transpose(2,0,1))[None]})[0][0]; sc=p[:,4]*p[:,5]
        if best is None or sc.max()>best[1].max(): best=(p,sc)
    p,sc=best; xy=(p[:,:2]+G)*ST; wh=np.exp(p[:,2:4])*ST; b=np.concatenate([xy-wh/2,wh],1)/r; k=cv2.dnn.NMSBoxes(b.tolist(),sc.tolist(),th,.5); return [(b[i],float(sc[i])) for i in np.array(k).flatten()]
def faces(im,th):
    h,w=im.shape[:2]; o=[]
    for k in(1.,2.):
        d=cv2.FaceDetectorYN.create(f'{R}/modeles/yunet.onnx','',(int(w*k),int(h*k)),th,.3,2000); r=d.detect(cv2.resize(im,(int(w*k),int(h*k))))[1]; o+=[] if r is None else [(x[:4]/k,float(x[14])) for x in r]
    b=[f[0].tolist() for f in o]; k=cv2.dnn.NMSBoxes(b,[f[1] for f in o],th,.35) if o else []; return [o[i] for i in np.array(k).flatten()]
def etat(im,HI=.8,LO=.3,MINF=20,MAXN=12):
    F=faces(im,LO); P=persons(im,.25); strong=[f for f in F if f[1]>=HI]; why=[]
    if not F and not P: return 'NONE_FOUND',F,P,[]
    if any(f[1]<HI for f in F): why.append(f'{sum(f[1]<HI for f in F)} visage(s) douteux')
    if any(f[0][3]<MINF for f in F): why.append('visages trop petits')
    if len(F)>MAXN: why.append('foule')
    def has(b):                                       # la personne a-t-elle un visage net dans son tiers superieur ?
        return any(b[0]-.1*b[2]<=f[0][0]+f[0][2]/2<=b[0]+1.1*b[2] and b[1]-.15*b[3]<=f[0][1]+f[0][3]/2<=b[1]+.6*b[3] for f in strong)
    n=sum(not has(b) for b,s in P)
    if n: why.append(f'{n} personne(s) sans visage net')
    if not strong: why.append('aucun visage net')
    return ('UNCERTAIN' if why else 'RELIABLE'),F,P,why
if __name__=='__main__':
    for f in sorted(glob.glob(f'{R}/photos/*.jpg')):
        hr=cv2.imread(f); s=960/max(hr.shape[:2]); im=cv2.resize(hr,None,fx=s,fy=s,interpolation=cv2.INTER_AREA); e,F,P,w=etat(im); print(f'{os.path.basename(f)[:-4]:12} {e:10} visages {len(F):4} personnes {len(P):3}  {"; ".join(w)}')
