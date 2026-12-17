import java.util.Map;

class PermissionHelper {}

abstract class Tool<P, O> {
    public O apply(PermissionHelper h, Map<String, Object> m) {
        return null;
    }

    public abstract O apply(PermissionHelper h, P p);
}

abstract class Dispatch<P> {
    public String pick(String s) {
        return "concrete";
    }

    public abstract String pick(P p);
}

public class Main {
    static <X> X any() {
        return null;
    }

    static PermissionHelper eq(PermissionHelper p) {
        return p;
    }

    static String probe(Tool<Map<String, Object>, String> tool) {
        return tool.apply(eq(new PermissionHelper()), any());
    }

    static String probeDispatch(Dispatch<String> dispatch) {
        return dispatch.pick("x");
    }

    public static void main(String[] args) {
        System.out.println("ok");
    }
}
