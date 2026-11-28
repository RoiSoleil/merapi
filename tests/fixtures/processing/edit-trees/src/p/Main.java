package p;

public class Main {
    public static void main(String[] args) {
        Point p = new Point(1, 2);
        System.out.println(Point.EDITED + " " + p.getX() + " " + p.getY() + " " + p.sum() + " " + p);
        System.out.println(java.lang.reflect.Modifier.isFinal(Point.class.getModifiers()));
        for (java.lang.reflect.Field f : Point.class.getDeclaredFields()) {
            System.out.println(f.getName());
        }
        try {
            new Point(0, 0).boom();
        } catch (IllegalStateException e) {
            StackTraceElement top = e.getStackTrace()[0];
            System.out.println(top.getMethodName() + ":" + top.getLineNumber());
        }
    }
}
