package enclosingctor;

class Enclosing {
    static Object e(String a) {
        class D {
            Object o;
            D() { o = new Object() { public String toString() { return a; } }; }
            D(int i) { class L { } o = new L(); }
        }
        return new D().o.getClass().getEnclosingConstructor();
    }

    public static void main(String[] args) {
        System.out.println(e("a"));
    }
}
