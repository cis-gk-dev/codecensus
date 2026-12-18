using System;
using System.Web.UI;

namespace Contoso.Portal.Web
{
    public partial class DefaultPage : Page
    {
        protected void Page_Load(object sender, EventArgs e)
        {
            Greeting.Text = "Welcome";
        }
    }
}
