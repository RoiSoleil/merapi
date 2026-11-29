package p;

public class A {
    public static void main(String[] args) {
        badOne();
        System.out.println("ran");
    }

    static void badOne() {
    }

    int good() {
        return "1";
    }

    void badTwo() {
    }
}
