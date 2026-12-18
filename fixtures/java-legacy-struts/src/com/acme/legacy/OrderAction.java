package com.acme.legacy;

import javax.servlet.http.HttpServletRequest;
import javax.servlet.http.HttpServletResponse;
import org.apache.struts.action.Action;
import org.apache.struts.action.ActionForm;
import org.apache.struts.action.ActionForward;
import org.apache.struts.action.ActionMapping;
import org.hibernate.Session;

public class OrderAction extends Action {
    @Override
    public ActionForward execute(ActionMapping m, ActionForm f, HttpServletRequest req,
            HttpServletResponse res) {
        Session s = null;
        return m.findForward("ok");
    }
}
