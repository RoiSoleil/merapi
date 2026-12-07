public class Main<T> extends Parent<Integer> {
    public static void main(String[] args) {
        new Main<String>().run();
    }

    T i;

    void run() {
        super.i = 10;
        Inner in = new Inner();
        System.out.println(in.post());
        System.out.println(super.i);
    }

    class Inner {
        Integer post() {
            return Main.super.i++;
        }
    }
}

class Parent<T> {
    protected T i;
}
