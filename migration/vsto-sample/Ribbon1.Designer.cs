namespace DnaCalcVstoSample
{
    partial class Ribbon1 : Microsoft.Office.Tools.Ribbon.RibbonBase
    {
        /// <summary>
        /// Required designer variable.
        /// </summary>
        private System.ComponentModel.IContainer components = null;

        public Ribbon1()
            : base(Globals.Factory.GetRibbonFactory())
        {
            InitializeComponent();
        }

        /// <summary> 
        /// Clean up any resources being used.
        /// </summary>
        /// <param name="disposing">true if managed resources should be disposed; otherwise, false.</param>
        protected override void Dispose(bool disposing)
        {
            if (disposing && (components != null))
            {
                components.Dispose();
            }
            base.Dispose(disposing);
        }

        #region Component Designer generated code

        /// <summary>
        /// Required method for Designer support - do not modify
        /// the contents of this method with the code editor.
        /// </summary>
        private void InitializeComponent()
        {
            this.sampleTab = this.Factory.CreateRibbonTab();
            this.testGroup = this.Factory.CreateRibbonGroup();
            this.writeButton = this.Factory.CreateRibbonButton();
            this.paneButton = this.Factory.CreateRibbonButton();
            this.messageButton = this.Factory.CreateRibbonButton();
            this.sampleTab.SuspendLayout();
            this.testGroup.SuspendLayout();
            this.SuspendLayout();
            // 
            // sampleTab
            // 
            this.sampleTab.Groups.Add(this.testGroup);
            this.sampleTab.Label = "VSTO Sample";
            this.sampleTab.Name = "sampleTab";
            // 
            // testGroup
            // 
            this.testGroup.Items.Add(this.writeButton);
            this.testGroup.Items.Add(this.paneButton);
            this.testGroup.Items.Add(this.messageButton);
            this.testGroup.Label = "Test";
            this.testGroup.Name = "testGroup";
            // 
            // writeButton
            // 
            this.writeButton.Label = "Write to cell";
            this.writeButton.Name = "writeButton";
            this.writeButton.Click += new Microsoft.Office.Tools.Ribbon.RibbonControlEventHandler(this.writeButton_Click);
            // 
            // paneButton
            // 
            this.paneButton.Label = "Show pane";
            this.paneButton.Name = "paneButton";
            this.paneButton.Click += new Microsoft.Office.Tools.Ribbon.RibbonControlEventHandler(this.paneButton_Click);
            // 
            // messageButton
            // 
            this.messageButton.Label = "Show message";
            this.messageButton.Name = "messageButton";
            this.messageButton.Click += new Microsoft.Office.Tools.Ribbon.RibbonControlEventHandler(this.messageButton_Click);
            // 
            // Ribbon1
            // 
            this.Name = "Ribbon1";
            this.RibbonType = "Microsoft.Excel.Workbook";
            this.Tabs.Add(this.sampleTab);
            this.sampleTab.ResumeLayout(false);
            this.sampleTab.PerformLayout();
            this.testGroup.ResumeLayout(false);
            this.testGroup.PerformLayout();
            this.ResumeLayout(false);

        }

        #endregion

        internal Microsoft.Office.Tools.Ribbon.RibbonTab sampleTab;
        internal Microsoft.Office.Tools.Ribbon.RibbonGroup testGroup;
        internal Microsoft.Office.Tools.Ribbon.RibbonButton writeButton;
        internal Microsoft.Office.Tools.Ribbon.RibbonButton paneButton;
        internal Microsoft.Office.Tools.Ribbon.RibbonButton messageButton;
    }

    partial class ThisRibbonCollection
    {
        internal Ribbon1 Ribbon1
        {
            get { return this.GetRibbon<Ribbon1>(); }
        }
    }
}
