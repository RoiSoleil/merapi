package p;

public class Main {
    Aux field = new Aux();
    p.Aux qualified;

    void use() {
        Aux.hello();
        Object o = (Aux) null;
        Aux[] arr = new Aux[0];
    }

    @SuppressWarnings("auxiliaryclass")
    void quiet() {
        Aux.hello();
    }
}
