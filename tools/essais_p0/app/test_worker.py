import subprocess,struct,sys,glob,os,cv2,numpy as np,time
b=os.path.dirname(os.path.dirname(os.path.abspath(__file__))); W=subprocess.Popen([sys.argv[1]],stdin=subprocess.PIPE,stdout=subprocess.PIPE)
def q(l):
    W.stdin.write((l+'\n').encode()); W.stdin.flush(); e,w,h,us,n=struct.unpack('<5I',W.stdout.read(20)); return e,w,h,us,W.stdout.read(n)
ko=0
for f in sorted(glob.glob(f'{b}/photos/*.jpg'))[:12]+[f'{b}/e3/t/rs_brut.tif',f'{b}/e3/t/rs.png',f'{b}/photos/lot1.json']:
    t=time.time(); e,w,h,_,m=q('O '+f); d=time.time()-t
    if e: print(os.path.basename(f),'refus propre :',m.decode()[:80]); continue
    e,w,h,us,p=q('R 0 0 0 0 0'); a=np.frombuffer(p,np.uint8).reshape(h,w,4)[...,2::-1]; r=cv2.imread(f); r=cv2.resize(r,(w,h),interpolation=cv2.INTER_AREA).astype(int); m=np.abs(a-r).mean(); ko+=m>4; print(os.path.basename(f),f'{w}x{h} ouverture {d:.2f} s, ecart moyen avec OpenCV {m:.2f}/255')
print('anomalies',ko); print(q('Z')[4],q('R 1 2')[4],q('R nan 0 0 0 0')[4]); W.stdin.close(); print('fin propre',W.wait(5))
