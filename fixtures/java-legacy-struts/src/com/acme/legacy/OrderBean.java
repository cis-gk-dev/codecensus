package com.acme.legacy;

import javax.ejb.Stateless;
import javax.ejb.EJB;
import javax.annotation.Resource;

@Stateless
@LedgerAudit
public class OrderBean {
    @EJB private AuditBean audit;
    @Resource private javax.sql.DataSource ds;

    @Deprecated
    public void close() { }
}
