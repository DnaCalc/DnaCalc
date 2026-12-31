# Dropping a job on Blue marks it Sent under Red unless another job is hidden

**High · wrong saved dispatch.** Board highlights the destination the dispatcher chose, then records a 250 job against a different crew. The total sent looks right. A formula on a third job determines whether this happens. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [crew26.xlsx](cases/crew26.xlsx). In Grid select [C4](cases/startbooth26e.png). Booth is on Hold with Red. Its crew is plain text. Lights is already Sent with Blue. Only [Sign in row 2](cases/crewin26a.png) uses a formula for Crew, `=F2`. G2 and G3 total the cost sent with each crew.
2. Switch to Board. Check **Status** in Lanes, **Crew** in Across and **Cost** in Total. Leave Find cards empty.
3. Drag **Booth** from the upper left onto **Lights** at the lower right. Pause over the centre of Lights until [the Blue part of Sent has an outline](cases/ondrop26e.png), then release.
4. Return to Grid, select C4 and choose File → Save As. Open [the download](cases/dispatch26g.xlsx) in a fresh session. Check B4, C4 and G2:G4.
5. For comparison, open the original fresh. Before dragging, [type `t` in Find cards](cases/ondrop26h.png). This leaves Booth and Lights visible and hides Sign. Repeat the same drop, save and reopen.

**Observed.** With all cards visible, [Booth lands in Red’s Sent group](cases/offdrop26e.png) without warning. Board changes the status alone. With the search active, it changes both fields. The downloads retain the following figures.

| Cards visible during the drag | Booth status | Booth crew | Red sent | Blue sent | Total sent |
|---|---|---|---:|---:|---:|
| [All three](cases/backbooth26g.png) | Sent | Red | 250 | 120 | 370 |
| [Booth and Lights](cases/backbooth26h.png) | Sent | Blue | 0 | 370 | 370 |

**Expected.** Blue should receive Lights and Booth, 120 + 250 = 370, in both runs. The Board guide in `docs/design/front-end/BOARD.md` describes a move as entering the destination value and search as a window setting. Neither cell being changed contains a formula. If Board cannot make the whole move, the job should stay on Hold with a warning.

**Frequency.** 2/2 fresh opens without search saved Sent and Red. In one, Undo restored Hold and Redo dispatched with Red again. 2/2 fresh opens with the search [saved Sent and Blue](cases/dispatch26h.xlsx). I reopened and resaved all four downloads. In another fresh control I replaced only C2 with the word Red. Both Boards looked the same before the drag. [Booth went to Blue](cases/outbooth26f.png) with all three jobs visible.

**If the job itself has a formula.** In another 2/2 fresh opens I dragged [Sign onto Lights](cases/ondrop26a.png) instead. [Sign also moved to Sent under Red](cases/offdrop26b.png). [The saved file](cases/dispatch26b.xlsx) [reopened with 750 sent by Red and 120 by Blue](cases/crewopen26b.png). One run included Undo and Redo. Replacing C2 with Red first [moved Sign to Blue](cases/offdrop26c.png) and [gave Blue 870](cases/crewopen26c.png) in 2/2 controls.

[Adding a new lunch order](unpacked-lunch.md) also depends on a search. Here an existing job gets dispatched, both crews have distinct labels, and every cell remains populated.

**Recheck on `b0bf095da98eb7e12151ec911259a33ff1259d26`.** In 2/2 fresh opens the Booth drag [saved Red with 250](cases/crew43blue43b.png). With the search for `t`, one fresh control [saved Blue with 370](cases/crew43blue43c.png). All three files kept those totals on reopening and resaving.

## A drop in January releases the order at December’s price

**High · wrong month and a 315 shortfall.** Chrome 143, prebuilt page `b0bf095da98eb7e12151ec911259a33ff1259d26`. Here the Across field contains dates. No order has a formula in that field.

1. Open [monthpick43.xlsx](cases/monthpick43.xlsx) in a fresh session. Parcel was booked for December but its three pallets were collected in January. The fee is 145 per pallet in December and 250 in January. Bulk already accounts for 500 in January.
2. Select C2 and switch to Board. Check Status in Lanes, Pickup by month in Across and Charge in Total.
3. Drag Parcel onto Bulk. Pause until [the January part of Done has an outline](cases/ondrop26pickup43a.png) and release. Check the Done cards. Click Undo, then Redo.
4. Return to Grid and select C2. Use File → Save As and open [the download](cases/pickup43b.xlsx) in a fresh session. Check B2, C2, E2 and H2:H4.

**Observed in 2/2 fresh runs.** Board [marked Parcel Done under December](cases/offdrop26pickup43b.png) without asking for the date. Undo restored Booked. Redo again marked it Done at the old price. [Both downloads reopened](cases/backpickup43b.png) with December 28 and a total of 935, including 435 for Parcel.

**Expected.** A month alone cannot specify the day. If the drop cannot complete the move, leave Parcel booked and ask for its January date before recording a release. The outline around January gives the clerk reason to believe the order will go there.

**Control.** In a fresh open, select Parcel on Board and press Enter. Set Pickup to `1/9/2027`, press Tab and close the panel. Select Parcel and press Ctrl+Right. After saving and reopening, [all five pallets were in January](cases/backpickup43c.png) at 250 each. Parcel alone was 750 and the total was 1,250.
