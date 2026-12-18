<%@ page language="java" import="java.util.*" %>
<%@ taglib uri="/WEB-INF/struts-bean.tld" prefix="bean" %>
<%! private int hits = 0; %>
<% List items = (List) request.getAttribute("items");
   for (int i = 0; i < items.size(); i++) { %>
  <li><%= items.get(i) %></li>
<% } %>
<% hits++; %>
