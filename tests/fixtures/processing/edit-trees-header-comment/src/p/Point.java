package p;

import org.merapi.testproc.Edit;

@Deprecated(forRemoval = false) // do not remove, see the doc
@Edit
/* the class */ public class Point {
    private final int x;

    public Point(int x) {
        this.x = x;
    }
}
