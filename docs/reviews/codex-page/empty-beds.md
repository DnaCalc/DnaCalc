# What-if gives a 26% chance of a 750 charge for an empty bed that costs 500

**High · misleading forecast.** A group organiser could set aside money for an impossible charge. What-if uses fractions of a guest even though the worksheet requires whole guests. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [twin11.xlsx](cases/twin11.xlsx) in a fresh session in a wide window. In Sheet1, Guests in B1 accepts only whole numbers from 1 to 100 with a Stop alert. Rooms in B2 is `=ROUNDUP(B1/2,0)`, Unused in B3 is `=2*B2-B1`, and Cost in B4 is `=B3*500`. Fifteen guests need eight twin rooms, leaving one empty bed.
2. Select B4 and switch to What-if. Read **What matters?**, **What does it take?** and **How sure?** for the saved target of 750. The low, middle and high guest counts are 13, 15 and 17.
3. In the Cost picture click the bottom dot in the rightmost stack of two. Check You try, then click **Enter in cells**. Click Drop and return to Grid. Check B1.
4. As a control, replace B3 with `=MOD(ROUND(B1,0),2)`, which counts the same empty beds for every permitted guest count. Return to What-if.

**Observed.** [The table](cases/tcalcb.png) gives a range of 0 to 500 and says 750 is unreachable. On the same screen, How sure? says the cost is at least 750 in 26 of 100 runs. [Thirteen of 50 dots](cases/tdotsb.png) clear that threshold. The dot in step 3 [costs 980.4172381 for 14.03916552 guests](cases/tsamplea.png). Enter in cells [refuses that number](cases/tblocka.png) under the worksheet's own rule. B1 stays at 15.

**Expected.** Even groups fill all beds. Odd groups leave exactly one empty. This holds outside 13–17 too. The only possible charges are 0 and 500, so the chance of reaching 750 is zero. The What-if section in `docs/user/README.md` describes each dot as “one possible future”. If the forecast can only sample a continuous guest count, the organiser needs a warning before relying on those odds.

**Frequency.** 2/2 independent opens through the refusal and the control. In each, 49 of the 50 original dots had costs other than 0 or 500. The [control](cases/tdotsinta.png) gave only 0 and 500 and a hit rate of 0 in 100. In the second session Undo brought back 26 in 100 and Redo restored zero.
