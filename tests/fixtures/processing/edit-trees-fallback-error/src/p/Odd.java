package p;

import org.merapi.testproc.Edit;

@Edit
public class Odd {
    private final int v = 5;

    @Edit
    void unprintable() {
        String s = v;
    }
}
