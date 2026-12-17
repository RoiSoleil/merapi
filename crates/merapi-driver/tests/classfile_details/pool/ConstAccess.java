package pool;

public class ConstAccess {
    private static final String SEC = "secret";

    static class Inner {
        String viaExpr(ConstAccess x) {
            return x.SEC;
        }

        String viaExprConcat(ConstAccess x) {
            return x.SEC + "!";
        }

        String viaType() {
            return ConstAccess.SEC;
        }

        String viaNew() {
            return new ConstAccess().SEC;
        }
    }
}
