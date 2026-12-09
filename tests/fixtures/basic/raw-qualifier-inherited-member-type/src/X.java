class A {
    class B<T> {
        T t;

        T getValue() {
            return t;
        }
    }
}

class C<T> extends A {
}

public class X {
    static C.B<Double> c = new C().new B<Double>();

    public static void main(String[] args) {
        C.B<String> temp = new C().new B<String>();
        temp.t = "one";
        String s = temp.getValue();
        System.out.println(s);
        C.B<? extends Number> n = new C().new B<Integer>();
        System.out.println(n.getValue());
        System.out.println(c.getValue());
    }
}
