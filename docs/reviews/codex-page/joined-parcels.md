# Correcting one letter in Board joins two parcel codes and halves the bill

**High · lost line break and wrong saved bill.** A courier records one parcel per line. The Row panel removes the separator during an ordinary correction, leaving a single code for two parcels. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [slips202.xlsx](cases/slips202.xlsx) in a fresh session. In Grid check [the two lines in C2](cases/parcels20a.png), B12 and C08. The van carries two parcels at 125.75 each. E2 counts the lines and F2 multiplies by the fee.
2. Switch to Board and double-click Van. [The Row panel shows B12C08 and Count 2](cases/parpanel20a.png). Click in Parcels. Press Home, Delete, type `D` and press Tab to correct the first parcel to D12.
3. Check Count and Bill. Click Close panel, switch to Grid and inspect C2. Choose File → Save As. Open [the saved copy](cases/boxes20b.xlsx) in a fresh session and select C2 and E2 in turn.

**Observed.** [Count falls to 1 and Bill to 125.75](cases/parafter20a.png). [The saved code is D12C08 on one line](cases/opened20b.png). The [line-count formula](cases/boxcheck20b.png) is unchanged. The courier now has three parcels instead of four on the sheet and 375.75 due instead of 501.50.

**Expected.** Only the B was deleted. D12 and C08 should remain separate, giving 251.50 for the van plus 250 for the truck. In a fresh control I tabbed out of Parcels unchanged, closed the panel, then used F2, Ctrl+Home, Delete, D and Enter in Grid C2. [The two codes, count and bill stayed correct](cases/opened20c.png) after reopening [the control](cases/boxes20c.xlsx).

**Frequency.** 2/2 fresh opens through saving, reopening and resaving. In the first run Undo restored both lines and Redo joined them again.

**App also loses the separator.** In 2/2 fresh opens of [slipform20.xlsx](cases/slipform20.xlsx), I switched to App, clicked Van parcels, pressed Home, Delete, D and Enter. [Two parcels](cases/apppre20d.png) became [one](cases/appwrong20e.png). Grid confirmed D12C08 and 375.75 outstanding before I [saved a copy](cases/appparc20e.xlsx). Returning to App and clicking Reset in both runs restored the original two lines and 501.50 due. I checked both in Grid. Reset also put back the original B.
