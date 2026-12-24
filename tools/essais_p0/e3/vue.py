import rawpy,cv2,os,sys,numpy as np
b=os.path.dirname(os.path.abspath(__file__)); T=[]
for f in sys.argv[1:]:
    with rawpy.imread(f'{b}/raw/{f}') as r: c=r.postprocess(half_size=True,use_camera_wb=True)[...,::-1]
    k=300/max(c.shape[:2]); c=cv2.resize(c,None,fx=k,fy=k,interpolation=cv2.INTER_AREA); o=np.full((325,305,3),35,np.uint8); o[:c.shape[0],:c.shape[1]]=c; cv2.putText(o,f[:34],(3,318),0,.42,(255,255,255),1); T.append(o)
cv2.imwrite(f'{b}/planche_raw2.jpg',np.hstack(T))
