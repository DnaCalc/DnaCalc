import xloil as xlo

@xlo.func
def PyAdd(a: float, b: float) -> float:
    return a + b

@xlo.func
def PyGreet(name: str) -> str:
    return "Hello from Python, " + name
