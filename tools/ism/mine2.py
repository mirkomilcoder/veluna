import sys; part=int(sys.argv[1]); parts=2
src=open("data2.py").read().split("X,Y,G=[],[],[]")[0]; exec(src)
rng=np.random.default_rng(int(sys.argv[2])+part)
import torch; from train2 import Net; torch.set_num_threads(1)
m=Net(); m.load_state_dict(torch.load("n2.pt")); m.eval(); base=N
def long(x,ns):
    global N
    N=len(x); 
    if N>=70000: x=x[:70000]; N=70000
    y=dress(x,ns); N=base; return y*32768
def windows(x):
    e=emb(x); e=np.stack([e[i:i+8] for i in range(len(e)-7)])
    with torch.no_grad(): return e,torch.sigmoid(m(torch.from_numpy(e))).numpy()
X=[];Y=[];G=[];tot=bad=0
for fi,f in enumerate(sorted(glob.glob("out/*.npz"))):
    if fi%parts!=part or any(h in f for h in HOLD): continue
    ps,pa,pe,ns=load(f)
    for n in ns:
        for _ in range(2):
            k=rng.uniform(.8,1.25); x=np.interp(np.arange(0,len(n)-1,k),np.arange(len(n)),n)
            e,s=windows(long(np.concatenate([np.zeros(base-1280),x,np.zeros(6000)]).astype(np.int16),ns)); tot+=1; bad+=s.max()>.8
            w=np.flatnonzero(s>.12); w=rng.permutation(w)[:5]; w=np.concatenate([w,rng.integers(0,len(s),1)])
            for q in w: X.append(e[q].astype(np.float16)); Y.append(0); G.append(False)
    print(f,tot,int(bad),len(X),flush=True)
np.savez(f"em{sys.argv[2]}{part}.npz",X=np.stack(X),Y=np.array(Y),G=np.array(G)); print("BITDI")
