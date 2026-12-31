import numpy as np, torch, glob, sys, time
from torch import nn
import torch.nn.functional as F
torch.manual_seed(1); torch.set_num_threads(2)
class Net(nn.Module):
    def __init__(s):
        super().__init__(); s.register_buffer("mu",torch.zeros(96)); s.register_buffer("sd",torch.ones(96))
        s.a=nn.Conv1d(96,128,3); s.b=nn.Conv1d(128,96,3); s.c=nn.Linear(96*4,96); s.d=nn.Linear(96,1); s.p=nn.Dropout(.3)
    def forward(s,x):
        x=((x-s.mu)/s.sd).transpose(1,2); x=s.p(F.relu(s.a(s.p(x)))); x=F.relu(s.b(x)); x=F.relu(s.c(s.p(x.flatten(1)))); return s.d(s.p(x))[:,0]
def load():
    Z=[np.load(f) for f in sorted(glob.glob("e[0-9m]*.npz"))]
    G=[z["G"].copy() for z in Z]
    for f,g in zip(sorted(glob.glob("e[0-9m]*.npz")),G):
        if f in ("e0.npz","e1.npz"): g[-4500:]=False
    global W; W=np.concatenate([np.full(len(z["Y"]),.35 if f.startswith("em") else 1.,np.float32) for f,z in zip(sorted(glob.glob("e[0-9m]*.npz")),Z)])
    return np.concatenate([z["X"] for z in Z]).astype(np.float32),np.concatenate([z["Y"] for z in Z]),np.concatenate(G)
if __name__=="__main__":
    X,Y,G=load(); print(X.shape,(Y==1).sum(),G.sum(),flush=True); EP=int(sys.argv[1])
    m=Net(); m.mu[:]=torch.from_numpy(X.reshape(-1,96).mean(0)); m.sd[:]=torch.from_numpy(X.reshape(-1,96).std(0)+1e-3)
    X=torch.from_numpy(X); T=torch.from_numpy((Y==1).astype(np.float32)); tr=torch.from_numpy(np.flatnonzero(~G)); va=np.flatnonzero(G); BS=512
    opt=torch.optim.AdamW(m.parameters(),1e-3,weight_decay=1e-2); sch=torch.optim.lr_scheduler.OneCycleLR(opt,2e-3,total_steps=EP*(len(tr)*2//3//BS)+2,pct_start=.1)
    for ep in range(EP):
        m.train(); t=time.time(); tot=0; q=tr[torch.multinomial(torch.from_numpy(W)[tr],len(tr)*2//3)]
        for i in range(0,len(q)-BS+1,BS):
            j=q[i:i+BS]; x=X[j]; 
            y=T[j]; l_=torch.from_numpy(np.random.beta(.2,.2,(len(j),1,1)).astype(np.float32)); r=torch.randperm(len(j))
            z=m(x*l_+x[r]*(1-l_)); yy=y*l_[:,0,0]+y[r]*(1-l_[:,0,0])
            l=F.binary_cross_entropy_with_logits(z,yy); opt.zero_grad(); l.backward(); opt.step(); sch.step(); tot+=l.item()
        m.eval()
        with torch.no_grad(): s=torch.sigmoid(m(X[va])).numpy()
        y=Y[va]
        if ep%4==3 or ep==EP-1: print(ep,round(tot/(len(tr)//BS),4),"hit@.5 %.3f @.8 %.3f"%((s[y==1]>.5).mean(),(s[y==1]>.8).mean()),"false@.5 %.4f @.8 %.4f"%((s[y!=1]>.5).mean(),(s[y!=1]>.8).mean()),int(time.time()-t),flush=True)
    torch.save(m.state_dict(),"n2.pt")

    m.eval(); out=[m.mu,1/m.sd,m.a.weight,m.a.bias,m.b.weight,m.b.bias,m.c.weight,m.c.bias,m.d.weight,m.d.bias]
    np.concatenate([o.detach().numpy().ravel() for o in out]).astype("<f4").tofile("head.f32"); print(sum(o.numel() for o in out))
