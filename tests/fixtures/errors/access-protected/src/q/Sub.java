package q;

import p.Base;

public class Sub extends Base {
    Sub() {
        super();
    }

    void ok(Sub other) {
        field = 1;
        this.field = 2;
        super.field = 3;
        other.field = 4;
        sfield = 5;
        Base.sfield = 6;
        method();
        super.method();
        other.method();
        smethod();
        Base.smethod();
    }

    void bad(Base base) {
        base.field = 1;
        base.method();
        base.pkgField = 2;
        base.pkgMethod();
        int h = p.Hidden.X;
    }
}
