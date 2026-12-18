package com.acme.billing;

import static com.acme.common.Strings.trim;

import javax.inject.Inject;

public class InvoiceService {
    private final Invoice template;

    @Inject
    public InvoiceService(Invoice template) {
        this.template = template;
    }

    public String label() {
        return trim("invoice");
    }
}
