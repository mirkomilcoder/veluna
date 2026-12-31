import numpy as np, onnxruntime as ort
MW=np.load("/tmp/ww/melw.npy"); HN=(.5-.5*np.cos(2*np.pi*np.arange(400)/400)).astype(np.float32)
o=ort.SessionOptions(); o.intra_op_num_threads=1; S=ort.InferenceSession("/tmp/ww/emb.onnx",o); IN=S.get_inputs()[0].name
def mel(x):
    """x: -32768..32767 -> frames x 32"""
    n=(len(x)-400)//160+1; i=np.arange(n)[:,None]*160+np.arange(400)
    p=np.abs(np.fft.rfft(x[i].astype(np.float32)*HN,512))**2
    return (10*np.log10(np.maximum(p@MW,1e-10))).astype(np.float32)
def emb(x):
    """An embedding for each 80 ms from the 76th frame on."""
    f=mel(x); f=np.maximum(f,f.max()-80)/10+2
    return S.run(None,{IN:f[None,None]})[0][0,:,:,0].T
