package p;

public class C extends q.B<String> implements Shape<String> {
    public String direct(int a) {
        return "C.direct";
    }

    public String generic(String a) {
        return "C.generic";
    }

    public String inherited(String a) {
        return "C.inherited";
    }

    public String covariant() {
        return "C.covariant";
    }
}
