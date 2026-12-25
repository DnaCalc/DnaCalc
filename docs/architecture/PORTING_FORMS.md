# Windows Forms in an add-in: how to bring them to DNA Calc

For an add-in's author who has panes and dialog boxes in Windows Forms, and wants the same add-in in Excel on Windows and
in DNA Calc on Linux and in a browser. .NET has Windows Forms on Windows only. The way here keeps one source:

- The build for Excel keeps Microsoft's Windows Forms and does not change.
- The build for DNA Calc references `DnaCalc.Forms.dll` (`crates/calc-form-pane/dotnet/Forms`). Its controls have the
  names, the namespace and the members of Windows Forms, and DNA Calc draws them with CalcForms, its own forms library.

So the Designer files compile in both builds as they are, and Visual Studio's designer still opens them. In the code behind
them one thing changes everywhere: what waits for the person's answer is awaited. What DNA Calc has nothing for is
missing from the library, and the compiler lists it.

The example is `crates/calc-form-pane/dotnet/PortedForms`: a customer pane from the samples of NetOffice, whose Designer
file is byte for byte the original, and an order dialog box with tabs, a group, a date, checks and questions.

![The order dialog box in DNA Calc on Linux](pictures/ported-order-form.webp)

## 1. Is it worth it?

| Your form | Do this |
|---|---|
| Labels, fields, buttons, lists, a table to look at, tabs | port it, as below |
| Charts, pictures, drawing of your own (`Paint`), rich text, drag and drop | a web page pane: [ADDIN_PANES.md](ADDIN_PANES.md) |
| Third-party grids and controls, ActiveX | a web page pane, or keep it for Windows |
| Cells that are edited in a `DataGridView` | put the fields of the chosen row beside the table, or edit in the sheet |
| WPF | a web page pane, or write the form again with these controls |
| No Windows Forms yet, a new form | this library, or `FormPane.cs`, which draws a form from code: [ADDIN_PANES.md](ADDIN_PANES.md#calcforms-panes) |

## 2. The project

Take the example's [project file](../../crates/calc-form-pane/dotnet/PortedForms/PortedForms.csproj). It has:

1. Two targets: `net472` (or `net8.0-windows`) for Excel, `net10.0` for DNA Calc.
2. `ExcelDnaForms.cs` and `DnaPane.cs` compiled into the add-in. The first adds to each build what the other one has, so
   that one source serves both.
3. For `net10.0` an import of `Forms/DnaCalc.Forms.targets`. It references the library, and leaves the pictures out of
   the `.resx` files, because .NET reads those on Windows only. A Designer file that asks for one gets `null`.
   An old project may need `EmbeddedResourceUseDependentUponConvention` set to `true` as in the example, so that the `.resx`
   is found under the name of its class in both builds.
4. For Excel `LangVersion` 14, because `MessageBox.ShowAsync` is added to Microsoft's class there.
5. For Excel, when `dotnet build` makes it and a `.resx` has pictures: `GenerateResourceUsePreserializedResources`, the package
   `System.Resources.Extensions`, and an [App.config](../../crates/calc-form-pane/dotnet/PortedForms/App.config) with its redirects. ExcelDna.AddIn
   puts that beside the add-in as `.xll.config`. Without the redirect the form with the pictures doesn't open, and Excel shows no message.
6. In the `.dna` file for Linux a `Reference` to `DnaCalc.Forms.dll` with `Pack="true"`.

## 3. The changes in the code

**Dialog boxes.** DNA Calc can't stop an add-in's code while the person thinks: in a browser nothing would be drawn meanwhile.

    if (form.ShowDialog() == DialogResult.OK) Write(form.Order);              // before
    if (await form.ShowDialogAsync() == DialogResult.OK) Write(form.Order);   // after

**Questions.**

    if (MessageBox.Show("Delete it?", "Orders", MessageBoxButtons.YesNo) == DialogResult.Yes) Delete();              // before
    if (await MessageBox.ShowAsync("Delete it?", "Orders", MessageBoxButtons.YesNo) == DialogResult.Yes) Delete();   // after

`MessageBox.Show` without an answer stays as it is. The code goes on at once, and the person sees the box when the command
has ended. The compiler refuses the old way of asking: `Show` gives nothing here, and `ShowDialog()` is an error that says what to write.

**Handlers and commands that await.** A handler becomes `private async void okButton_Click(...)`. A command of the add-in
stays a plain method and starts the rest, so that an exception reaches the person:

    [ExcelCommand(Name = "NEW.ORDER")]
    public static void NewOrder() => FormHost.Run(NewOrderAsync);

After an awaited box the code runs in a command again, so it can write to the workbook. In Excel both forms wait as
always, and the awaited lines go on at once.

**A question in `FormClosing`.** The form has to know at once whether it closes. Keep it open, ask, and close it again:

    e.Cancel = true;
    if (await MessageBox.ShowAsync("Discard this order?", ...) != DialogResult.OK) return;
    _discard = true;
    BeginInvoke(new Action(Close));

A plain `Close()` works in DNA Calc only. In Excel the answer comes while the form is still closing, and closing it again in that does nothing.

**Panes.** `TaskPanes.Create(new CustomerControl(), "Customers")` makes one in both programs; set `Visible` in a
command. In Excel it is `CustomTaskPaneFactory.CreateCustomTaskPane`.

**Changes from elsewhere.** A form is shown anew when its handler has ended, and also when other code of the add-in
changes a property. In a browser that last part needs a call of `Refresh()`, in a command.

**The workbook.** `ExcelReference`, `XlCall` and `ExcelDnaUtil.Application` work in a handler, because DNA Calc runs it as a
command of the add-in. In Excel the C API does not work in a handler of a form: use `Application` there, or
`ExcelAsyncUtil.QueueAsMacro`.

## 4. Controls

| Windows Forms | In DNA Calc |
|---|---|
| `Label` | the same. `TextAlign` is not shown: the text is at the left |
| `Button`, `CheckBox`, `RadioButton` | the same, with `&` keys and `DialogResult`. Images are not shown; a third state looks cleared |
| `TextBox` | the same: several lines, password, read only, `MaxLength`. `PlaceholderText` is a tip |
| `ComboBox`, `ListBox` | the same, with `DataSource`, `DisplayMember` and `ValueMember` |
| `CheckedListBox` | a row is chosen by its box, so chosen and checked go together |
| `ListView` | in `Details` a table with headings, else a list of the first texts. No images or groups |
| `DataGridView` | to look at and to choose rows: `DataSource`, `Columns`, `Rows`, `CurrentRow`. No editing in the cells |
| `TreeView` | an indented list; a double click or Enter opens a node |
| `NumericUpDown` | the same. A typed number counts from its first key |
| `DateTimePicker` | a field for the date and two arrows for the day. No calendar opens |
| `LinkLabel` | a button |
| `GroupBox`, `Panel`, `TabControl`, `SplitContainer`, `FlowLayoutPanel`, `TableLayoutPanel` | the same. The person can't move a splitter |
| `ToolTip`, `ErrorProvider` | the same; an error is a `!` beside the control with its text as the tip |
| `ProgressBar` | the percentage as a text |
| `PropertyGrid` | the names and values, to look at |
| `PictureBox`, `ImageList` | compile and keep their room; nothing is shown |
| `MenuStrip`, `ToolStrip`, `StatusStrip`, `ContextMenuStrip` | not there. Use the ribbon, buttons, a label |
| `WebView2` of `Microsoft.Web.WebView2.WinForms` | the same class, in the project `DnaCalc.WebView2`, for the add-in's own pages and without a network, in a pane and not in a dialog box: [CUSTOM_TASK_PANES.md](CUSTOM_TASK_PANES.md) |
| `RichTextBox`, `WebBrowser`, `MaskedTextBox`, `MonthCalendar`, `TrackBar`, `Timer` | not there |
| `OpenFileDialog`, `SaveFileDialog`, `ColorDialog`, `FontDialog` | not there, and `Application.GetOpenFilename` does not answer an add-in in a browser. Take the path in a `TextBox` |

`Anchor`, `Dock`, `Margin`, `Padding`, `MinimumSize` and the layout panels place controls as in Windows. A form that was designed on a
screen with larger text (`AutoScaleDimensions`) is brought back to the same size. In a pane that is lower than the
control was designed, the form scrolls; `MinimumSize` lowers that limit.

Colors, fonts and borders are kept and not shown, except bold. The form has the look of DNA Calc, dark or light.

## 5. Events

| Windows Forms | In DNA Calc |
|---|---|
| `Click` of buttons and boxes, `CheckedChanged`, `TextChanged`, `ValueChanged`, `SelectedIndexChanged`, `SelectionChangeCommitted` | the same |
| `ItemSelectionChanged`, `ItemChecked`, `ItemCheck`, `ColumnClick`, `ItemActivate`, `AfterSelect`, `SelectionChanged` | the same |
| `DoubleClick` of lists, tables and trees, `CellDoubleClick` | the same; the column of the cell is not known and is 0 |
| `Load`, `Shown`, `FormClosing`, `FormClosed`, `Resize` | the same |
| Enter and Escape | press `AcceptButton` and `CancelButton` of a dialog box |
| `Enter`, `Leave`, `Validating`, `Validated` | not there. Check in `TextChanged`, or when OK is pressed |
| `KeyDown`, `KeyPress`, `MouseMove` and the others of keys and the mouse | not there. For digits only use `NumericUpDown` |
| `Paint`, `DrawItem`, `CellFormatting` | not there. Format the text before you give it |
| `Click` of a label or a picture | not there. Use a button |

Events come in the order in which the person did things, each after the one before has been handled. An exception that a handler doesn't catch
is shown to the person, as Windows Forms does.

`Focus()` compiles, moves nothing and answers false. `InvokeRequired` is false: a form belongs to the thread that runs
the add-in's commands, and `await` brings your code back to it. In a browser there are no other threads.

`form.Show()` puts a form into a pane beside the sheet, since DNA Calc has no loose windows for add-ins.

## 6. COM add-ins

A user control that a COM add-in gives to `CreateCTP` works the same way: its base class is the `UserControl` of
`DnaCalc.Forms.dll`, and DNA Calc finds `ShowInPane`, `ClosePane` and `PaneClosed` on it. Nothing has to be connected.
