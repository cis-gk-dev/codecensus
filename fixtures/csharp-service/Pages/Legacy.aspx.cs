using System;

namespace Acme.Pages
{
    public partial class Legacy : System.Web.UI.Page
    {
        protected void Page_Load(object sender, EventArgs e)
        {
            if (!IsPostBack)
            {
                Heading.Text = "Orders";
            }
        }
    }
}
