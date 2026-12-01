package p;

import hidden.Secret;
import java.util.List;
import q.Qualified;

public class Api<T extends Secret> extends Base implements Secret.Nested {
    public Secret secret;
    protected List<Secret> secrets;
    Secret packagePrivate;
    public a.A fromAuto;
    public b.B fromTransitive;
    public java.sql.Connection sql;
    public java.util.logging.Logger logger;
    public Qualified qualified;
    public Local local;
    public Local.Inner inner;

    public Api() {
    }

    public Secret make(Secret s) throws hidden.Failure {
        return s;
    }

    @SuppressWarnings("exports")
    public Secret quiet() {
        return null;
    }

    private Secret hiddenMethod() {
        return null;
    }

    public static class Nested {
        public Secret nested;
    }
}

class Base {
}

class Local {
    public static class Inner {
    }
}
