package p;

@Deprecated
public class A {
    @FunctionalInterface
    interface F {
        void run(@Mark String s);
    }

    @SuppressWarnings("unused")
    public static void main(String[] args) {
        System.out.println("ok");
    }

    @Override
    public String toString() {
        return "A";
    }
}
