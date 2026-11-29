package p;

import org.merapi.testproc.Edit;

@Edit
public class Odd {
    private final int v = 5;

    @Edit
    void unprintable() {
        System.out.println(v);
    }

    void badName() {
    }

    public static void main(String[] args) {
        new Odd().unprintable();
    }
}
