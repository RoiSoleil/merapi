package p;

import org.merapi.testproc.Edit;

/** A point. */
@Edit
public class Point {
    // the x
    private final int x;
    private final int y;

    public Point(int x, int y) {
        this.x = x;
        this.y = y;
    }

    @Edit
    public int sum() {
        int s = x
                + "y";
        return s;
    }

    @Override
    public String toString() {
        return "(" + x + ", " + z + ")";
    }
}
