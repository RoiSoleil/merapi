import java.util.List;

public class Main {
    Object unused;
}

class Acc {
    private static class B {
        static class Inner {}
        private static class Hidden {}
    }

    static class Open {
        private static class Closed {}
    }

    B.Inner ok1;
    Acc.B.Hidden ok2;

    static class Nested {
        Acc.B.Inner ok3;
        Open.Closed ok4;
    }
}

class C2 {
    Acc.B.Inner f;
    Object g = new Acc.B.Inner();
    List<Acc.Open.Closed> h;
    Acc.Open fine;

    void m() {
        Acc.B.Inner local = null;
    }
}

class C3 extends Acc.B.Inner {}
