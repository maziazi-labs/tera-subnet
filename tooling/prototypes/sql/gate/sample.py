import os, sys
def f(x):
    if x:
        for i in range(3):
            if i % 2:
                try:
                    pass
                except Exception:
                    pass
    return eval(x)
