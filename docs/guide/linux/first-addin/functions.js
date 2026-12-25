CustomFunctions.associate("GROSS", (price, rate) => price * (1 + (rate ?? 0.15)));

// A streaming function: the cell changes each time setResult is called.
CustomFunctions.associate("CLOCK", invocation => {
  let seconds = 0;
  invocation.setResult(seconds);
  const timer = setInterval(() => invocation.setResult(++seconds), 1000);
  invocation.onCanceled = () => clearInterval(timer);
});
