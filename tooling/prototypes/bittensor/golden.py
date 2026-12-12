import math
def X(ratio, k=0.5, thr=0.25): return math.exp(-k*max(0.0, ratio-thr))
def P(lr, k=0.25, thr=3.0):   return math.exp(-k*max(0.0, lr-thr))
def I(r0, r, c0, c, ratio, lr, g=1):
    return g*(0.75*max(0,(r0-r)/r0)+0.25*max(0,(c0-c)/c0))*X(ratio)*P(lr)
print("A  honest        ", round(I(1_000_000,250_000,2e6,1.2e6,0.10,2),6))
print("B  heavy idx+bloat", round(I(1_000_000,250_000,2e6,1.2e6,0.60,5),6), "X",round(X(0.6),6),"P",round(P(5),6))
print("C  spammer ratio2.0, 90% R cut", round(I(1_000_000,100_000,2e6,1.0e6,2.0,2),6), "X",round(X(2.0),6))
print("D  compact 60% R cut ratio .1", round(I(1_000_000,400_000,2e6,1.6e6,0.10,2),6))
for r in (0.25,0.5,1.0,2.0,4.0): print("X(%.2f)=%.6f"%(r,X(r)))
for l in (3,4,6,10): print("P(%d)=%.6f"%(l,P(l)))
H=sum(1/r for r in range(2,11)); print("sybil10 total D", round(1+0.1*H,6))
print("R only gate: no gain", I(1e6,1.2e6,2e6,2.2e6,0.1,2))
print("top15% of N:", {n: math.ceil(0.15*n) for n in (8,20,56,63)})
# power-normalized weights gamma=2 for E=[0.66,0.34,0.10,0.04]
E=[0.66,0.34,0.10,0.04]; el=[e for e in E if e>0.05]; s=sum(e**2 for e in el); print([round(e**2/s,6) for e in el])
