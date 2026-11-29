package p;

class A extends q.B {
    String fromA() {
        return new T().id();
    }
}

class D extends C {
    String fromD() {
        return new T().id();
    }
}

public class Main {
    public static void main(String[] args) {
        System.out.println(new A().fromA() + " " + new D().fromD() + " " + new D().fromC());
    }
}
