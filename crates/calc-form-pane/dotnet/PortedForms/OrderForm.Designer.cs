namespace PortedForms
{
    partial class OrderForm
    {
        private System.ComponentModel.IContainer components = null;

        protected override void Dispose(bool disposing)
        {
            if (disposing && (components != null))
            {
                components.Dispose();
            }
            base.Dispose(disposing);
        }

        #region Windows Form Designer generated code

        private void InitializeComponent()
        {
            this.components = new System.ComponentModel.Container();
            this.tabs = new System.Windows.Forms.TabControl();
            this.orderPage = new System.Windows.Forms.TabPage();
            this.deliveryGroup = new System.Windows.Forms.GroupBox();
            this.dateLabel = new System.Windows.Forms.Label();
            this.datePicker = new System.Windows.Forms.DateTimePicker();
            this.collectRadio = new System.Windows.Forms.RadioButton();
            this.truckRadio = new System.Windows.Forms.RadioButton();
            this.unitCombo = new System.Windows.Forms.ComboBox();
            this.unitLabel = new System.Windows.Forms.Label();
            this.quantityBox = new System.Windows.Forms.NumericUpDown();
            this.quantityLabel = new System.Windows.Forms.Label();
            this.customerBox = new System.Windows.Forms.TextBox();
            this.customerLabel = new System.Windows.Forms.Label();
            this.extrasPage = new System.Windows.Forms.TabPage();
            this.notesBox = new System.Windows.Forms.TextBox();
            this.notesLabel = new System.Windows.Forms.Label();
            this.extrasList = new System.Windows.Forms.CheckedListBox();
            this.extrasLabel = new System.Windows.Forms.Label();
            this.okButton = new System.Windows.Forms.Button();
            this.cancelButton = new System.Windows.Forms.Button();
            this.errors = new System.Windows.Forms.ErrorProvider(this.components);
            this.tips = new System.Windows.Forms.ToolTip(this.components);
            this.tabs.SuspendLayout();
            this.orderPage.SuspendLayout();
            this.deliveryGroup.SuspendLayout();
            ((System.ComponentModel.ISupportInitialize)(this.quantityBox)).BeginInit();
            this.extrasPage.SuspendLayout();
            ((System.ComponentModel.ISupportInitialize)(this.errors)).BeginInit();
            this.SuspendLayout();
            // 
            // tabs
            // 
            this.tabs.Anchor = ((System.Windows.Forms.AnchorStyles)((((System.Windows.Forms.AnchorStyles.Top | System.Windows.Forms.AnchorStyles.Bottom) 
            | System.Windows.Forms.AnchorStyles.Left) 
            | System.Windows.Forms.AnchorStyles.Right)));
            this.tabs.Controls.Add(this.orderPage);
            this.tabs.Controls.Add(this.extrasPage);
            this.tabs.Location = new System.Drawing.Point(12, 12);
            this.tabs.Name = "tabs";
            this.tabs.SelectedIndex = 0;
            this.tabs.Size = new System.Drawing.Size(360, 226);
            this.tabs.TabIndex = 0;
            // 
            // orderPage
            // 
            this.orderPage.Controls.Add(this.deliveryGroup);
            this.orderPage.Controls.Add(this.unitCombo);
            this.orderPage.Controls.Add(this.unitLabel);
            this.orderPage.Controls.Add(this.quantityBox);
            this.orderPage.Controls.Add(this.quantityLabel);
            this.orderPage.Controls.Add(this.customerBox);
            this.orderPage.Controls.Add(this.customerLabel);
            this.orderPage.Location = new System.Drawing.Point(4, 22);
            this.orderPage.Name = "orderPage";
            this.orderPage.Padding = new System.Windows.Forms.Padding(3);
            this.orderPage.Size = new System.Drawing.Size(352, 200);
            this.orderPage.TabIndex = 0;
            this.orderPage.Text = "Order";
            this.orderPage.UseVisualStyleBackColor = true;
            // 
            // deliveryGroup
            // 
            this.deliveryGroup.Controls.Add(this.dateLabel);
            this.deliveryGroup.Controls.Add(this.datePicker);
            this.deliveryGroup.Controls.Add(this.collectRadio);
            this.deliveryGroup.Controls.Add(this.truckRadio);
            this.deliveryGroup.Location = new System.Drawing.Point(12, 100);
            this.deliveryGroup.Name = "deliveryGroup";
            this.deliveryGroup.Size = new System.Drawing.Size(325, 86);
            this.deliveryGroup.TabIndex = 6;
            this.deliveryGroup.TabStop = false;
            this.deliveryGroup.Text = "Delivery";
            // 
            // dateLabel
            // 
            this.dateLabel.AutoSize = true;
            this.dateLabel.Location = new System.Drawing.Point(12, 56);
            this.dateLabel.Name = "dateLabel";
            this.dateLabel.Size = new System.Drawing.Size(33, 13);
            this.dateLabel.TabIndex = 2;
            this.dateLabel.Text = "&Date:";
            // 
            // datePicker
            // 
            this.datePicker.Format = System.Windows.Forms.DateTimePickerFormat.Custom;
            this.datePicker.CustomFormat = "yyyy-MM-dd";
            this.datePicker.Location = new System.Drawing.Point(96, 52);
            this.datePicker.Name = "datePicker";
            this.datePicker.Size = new System.Drawing.Size(120, 20);
            this.datePicker.TabIndex = 3;
            // 
            // collectRadio
            // 
            this.collectRadio.AutoSize = true;
            this.collectRadio.Location = new System.Drawing.Point(96, 23);
            this.collectRadio.Name = "collectRadio";
            this.collectRadio.Size = new System.Drawing.Size(127, 17);
            this.collectRadio.TabIndex = 1;
            this.collectRadio.Text = "Customer &collects it";
            this.collectRadio.UseVisualStyleBackColor = true;
            this.collectRadio.CheckedChanged += new System.EventHandler(this.collectRadio_CheckedChanged);
            // 
            // truckRadio
            // 
            this.truckRadio.AutoSize = true;
            this.truckRadio.Checked = true;
            this.truckRadio.Location = new System.Drawing.Point(15, 23);
            this.truckRadio.Name = "truckRadio";
            this.truckRadio.Size = new System.Drawing.Size(66, 17);
            this.truckRadio.TabIndex = 0;
            this.truckRadio.TabStop = true;
            this.truckRadio.Text = "By &truck";
            this.truckRadio.UseVisualStyleBackColor = true;
            // 
            // unitCombo
            // 
            this.unitCombo.DropDownStyle = System.Windows.Forms.ComboBoxStyle.DropDownList;
            this.unitCombo.FormattingEnabled = true;
            this.unitCombo.Items.AddRange(new object[] {
            "Box",
            "Each",
            "Pallet"});
            this.unitCombo.Location = new System.Drawing.Point(236, 62);
            this.unitCombo.Name = "unitCombo";
            this.unitCombo.Size = new System.Drawing.Size(101, 21);
            this.unitCombo.TabIndex = 5;
            // 
            // unitLabel
            // 
            this.unitLabel.AutoSize = true;
            this.unitLabel.Location = new System.Drawing.Point(198, 65);
            this.unitLabel.Name = "unitLabel";
            this.unitLabel.Size = new System.Drawing.Size(29, 13);
            this.unitLabel.TabIndex = 4;
            this.unitLabel.Text = "&Unit:";
            // 
            // quantityBox
            // 
            this.quantityBox.Increment = new decimal(new int[] {
            10,
            0,
            0,
            0});
            this.quantityBox.Location = new System.Drawing.Point(108, 63);
            this.quantityBox.Maximum = new decimal(new int[] {
            10000,
            0,
            0,
            0});
            this.quantityBox.Name = "quantityBox";
            this.quantityBox.Size = new System.Drawing.Size(76, 20);
            this.quantityBox.TabIndex = 3;
            // 
            // quantityLabel
            // 
            this.quantityLabel.AutoSize = true;
            this.quantityLabel.Location = new System.Drawing.Point(12, 65);
            this.quantityLabel.Name = "quantityLabel";
            this.quantityLabel.Size = new System.Drawing.Size(49, 13);
            this.quantityLabel.TabIndex = 2;
            this.quantityLabel.Text = "&Quantity:";
            // 
            // customerBox
            // 
            this.customerBox.Location = new System.Drawing.Point(108, 27);
            this.customerBox.Name = "customerBox";
            this.customerBox.Size = new System.Drawing.Size(214, 20);
            this.customerBox.TabIndex = 1;
            this.tips.SetToolTip(this.customerBox, "The name on the invoice");
            this.customerBox.TextChanged += new System.EventHandler(this.customerBox_TextChanged);
            // 
            // customerLabel
            // 
            this.customerLabel.AutoSize = true;
            this.customerLabel.Location = new System.Drawing.Point(12, 30);
            this.customerLabel.Name = "customerLabel";
            this.customerLabel.Size = new System.Drawing.Size(54, 13);
            this.customerLabel.TabIndex = 0;
            this.customerLabel.Text = "Cu&stomer:";
            // 
            // extrasPage
            // 
            this.extrasPage.Controls.Add(this.notesBox);
            this.extrasPage.Controls.Add(this.notesLabel);
            this.extrasPage.Controls.Add(this.extrasList);
            this.extrasPage.Controls.Add(this.extrasLabel);
            this.extrasPage.Location = new System.Drawing.Point(4, 22);
            this.extrasPage.Name = "extrasPage";
            this.extrasPage.Padding = new System.Windows.Forms.Padding(3);
            this.extrasPage.Size = new System.Drawing.Size(352, 200);
            this.extrasPage.TabIndex = 1;
            this.extrasPage.Text = "Extras";
            this.extrasPage.UseVisualStyleBackColor = true;
            // 
            // notesBox
            // 
            this.notesBox.Location = new System.Drawing.Point(15, 120);
            this.notesBox.Multiline = true;
            this.notesBox.Name = "notesBox";
            this.notesBox.Size = new System.Drawing.Size(322, 66);
            this.notesBox.TabIndex = 3;
            // 
            // notesLabel
            // 
            this.notesLabel.AutoSize = true;
            this.notesLabel.Location = new System.Drawing.Point(12, 104);
            this.notesLabel.Name = "notesLabel";
            this.notesLabel.Size = new System.Drawing.Size(38, 13);
            this.notesLabel.TabIndex = 2;
            this.notesLabel.Text = "&Notes:";
            // 
            // extrasList
            // 
            this.extrasList.CheckOnClick = true;
            this.extrasList.FormattingEnabled = true;
            this.extrasList.Items.AddRange(new object[] {
            "Gift wrapping",
            "Insurance",
            "Express"});
            this.extrasList.Location = new System.Drawing.Point(15, 32);
            this.extrasList.Name = "extrasList";
            this.extrasList.Size = new System.Drawing.Size(322, 64);
            this.extrasList.TabIndex = 1;
            // 
            // extrasLabel
            // 
            this.extrasLabel.AutoSize = true;
            this.extrasLabel.Location = new System.Drawing.Point(12, 16);
            this.extrasLabel.Name = "extrasLabel";
            this.extrasLabel.Size = new System.Drawing.Size(39, 13);
            this.extrasLabel.TabIndex = 0;
            this.extrasLabel.Text = "&Extras:";
            // 
            // okButton
            // 
            this.okButton.Anchor = ((System.Windows.Forms.AnchorStyles)((System.Windows.Forms.AnchorStyles.Bottom | System.Windows.Forms.AnchorStyles.Right)));
            this.okButton.Location = new System.Drawing.Point(216, 250);
            this.okButton.Name = "okButton";
            this.okButton.Size = new System.Drawing.Size(75, 23);
            this.okButton.TabIndex = 1;
            this.okButton.Text = "OK";
            this.okButton.UseVisualStyleBackColor = true;
            this.okButton.Click += new System.EventHandler(this.okButton_Click);
            // 
            // cancelButton
            // 
            this.cancelButton.Anchor = ((System.Windows.Forms.AnchorStyles)((System.Windows.Forms.AnchorStyles.Bottom | System.Windows.Forms.AnchorStyles.Right)));
            this.cancelButton.DialogResult = System.Windows.Forms.DialogResult.Cancel;
            this.cancelButton.Location = new System.Drawing.Point(297, 250);
            this.cancelButton.Name = "cancelButton";
            this.cancelButton.Size = new System.Drawing.Size(75, 23);
            this.cancelButton.TabIndex = 2;
            this.cancelButton.Text = "Cancel";
            this.cancelButton.UseVisualStyleBackColor = true;
            // 
            // errors
            // 
            this.errors.ContainerControl = this;
            // 
            // OrderForm
            // 
            this.AcceptButton = this.okButton;
            this.AutoScaleDimensions = new System.Drawing.SizeF(6F, 13F);
            this.AutoScaleMode = System.Windows.Forms.AutoScaleMode.Font;
            this.CancelButton = this.cancelButton;
            this.ClientSize = new System.Drawing.Size(384, 285);
            this.Controls.Add(this.cancelButton);
            this.Controls.Add(this.okButton);
            this.Controls.Add(this.tabs);
            this.FormBorderStyle = System.Windows.Forms.FormBorderStyle.FixedDialog;
            this.MaximizeBox = false;
            this.MinimizeBox = false;
            this.Name = "OrderForm";
            this.StartPosition = System.Windows.Forms.FormStartPosition.CenterParent;
            this.Text = "New order";
            this.FormClosing += new System.Windows.Forms.FormClosingEventHandler(this.OrderForm_FormClosing);
            this.Load += new System.EventHandler(this.OrderForm_Load);
            this.tabs.ResumeLayout(false);
            this.orderPage.ResumeLayout(false);
            this.orderPage.PerformLayout();
            this.deliveryGroup.ResumeLayout(false);
            this.deliveryGroup.PerformLayout();
            ((System.ComponentModel.ISupportInitialize)(this.quantityBox)).EndInit();
            this.extrasPage.ResumeLayout(false);
            this.extrasPage.PerformLayout();
            ((System.ComponentModel.ISupportInitialize)(this.errors)).EndInit();
            this.ResumeLayout(false);

        }

        #endregion

        private System.Windows.Forms.TabControl tabs;
        private System.Windows.Forms.TabPage orderPage;
        private System.Windows.Forms.TabPage extrasPage;
        private System.Windows.Forms.Label customerLabel;
        private System.Windows.Forms.TextBox customerBox;
        private System.Windows.Forms.Label quantityLabel;
        private System.Windows.Forms.NumericUpDown quantityBox;
        private System.Windows.Forms.Label unitLabel;
        private System.Windows.Forms.ComboBox unitCombo;
        private System.Windows.Forms.GroupBox deliveryGroup;
        private System.Windows.Forms.RadioButton truckRadio;
        private System.Windows.Forms.RadioButton collectRadio;
        private System.Windows.Forms.Label dateLabel;
        private System.Windows.Forms.DateTimePicker datePicker;
        private System.Windows.Forms.Label extrasLabel;
        private System.Windows.Forms.CheckedListBox extrasList;
        private System.Windows.Forms.Label notesLabel;
        private System.Windows.Forms.TextBox notesBox;
        private System.Windows.Forms.Button okButton;
        private System.Windows.Forms.Button cancelButton;
        private System.Windows.Forms.ErrorProvider errors;
        private System.Windows.Forms.ToolTip tips;
    }
}
