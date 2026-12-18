<%@ Page Language="C#" CodeBehind="Default.aspx.cs" Inherits="Contoso.Billing.DefaultPage" %>
<html><body>
<form runat="server">
  <asp:Label ID="Total" runat="server" />
  <%= DateTime.Now %>
  <% if (IsPostBack) { %> posted <% } %>
</form>
</body></html>
