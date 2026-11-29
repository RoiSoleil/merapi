package org.merapi.testproc;

import javax.tools.Diagnostic;

public final class StrictPlugin extends CountPlugin {
    @Override
    public String getName() {
        return "Strict";
    }

    @Override
    Diagnostic.Kind kind() {
        return Diagnostic.Kind.ERROR;
    }
}
