package pool;

public class ConstSub extends ConstBase {
    String viaExpr(ConstSub s) {
        return s.SC;
    }

    String viaBaseExpr(ConstBase s) {
        return s.SC;
    }

    String viaType() {
        return ConstSub.SC;
    }

    String viaBaseType() {
        return ConstBase.SC;
    }

    String viaProtectedExpr(ConstSub s) {
        return s.PC;
    }
}
