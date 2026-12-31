"""Turns the speech into what the listener sees: windows of 1.6 s."""
import numpy as np, sys, glob, random, os
from scipy.signal import fftconvolve, lfilter
R=16000; WIN=400; HOP=160; NFFT=512; MEL=40; FR=160; N=WIN+HOP*(FR-1)
def melbank():
    m=lambda f:2595*np.log10(1+f/700); inv=lambda x:700*(10**(x/2595)-1)
    p=inv(np.linspace(m(80),m(7600),MEL+2)); f=np.arange(NFFT//2+1)*R/NFFT
    return np.stack([np.clip(np.minimum((f-p[i])/(p[i+1]-p[i]),(p[i+2]-f)/(p[i+2]-p[i+1])),0,None) for i in range(MEL)]).astype(np.float32)
BANK=melbank(); HANN=np.hanning(WIN+1)[:-1].astype(np.float32)
def logmel(x):
    """x: float -1..1, N samples -> FR x MEL"""
    i=np.arange(FR)[:,None]*HOP+np.arange(WIN)
    s=np.abs(np.fft.rfft(x[i]*HANN,NFFT))**2
    return np.log(s@BANK.T+1e-6)
def norm(f):
    """The same however loud: against the loudest in the window."""
    top=np.sort(f.mean(1))[-FR//10:].mean()
    return np.clip((f-top)/4+.5,-2,2)
