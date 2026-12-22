package p;

public class A<T> {
    Object direct(int a) {
        return "A.direct";
    }

    Object generic(T a) {
        return "A.generic";
    }

    protected Object inherited(T a) {
        return "A.inherited";
    }

    Object covariant() {
        return "A.covariant";
    }

    public static void main(String[] args) {
        A<String> c = new C();
        System.out.println(c.direct(1) + " " + c.generic("") + " " + c.inherited("") + " " + c.covariant());
        Same s = new Again();
        System.out.println(((A<String>) s).covariant() + " " + s.covariant());
        Shape<String> i = new C();
        System.out.println(i.generic(""));
    }
}

class Same extends A<String> {
    Number covariant() {
        return 1;
    }
}

class Again extends q.Middle {
    Integer covariant() {
        return 2;
    }
}

interface Shape<T> {
    Object generic(T a);
}
