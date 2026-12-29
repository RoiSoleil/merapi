public class Main<T extends A & p.Visible> {
    T t;

    Main(T t) {
        this.t = t;
    }

    void run() {
        System.out.println(this.t.value);
        System.out.println(t.value);
    }

    public static void main(String[] args) {
        new Main<>(new Both()).run();
    }
}

class A {
}

class Both extends A implements p.Visible {
}
