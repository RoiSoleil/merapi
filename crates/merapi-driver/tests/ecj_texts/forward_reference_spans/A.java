enum Days {
    Monday("Mon", Days.OFFSET + 0),
    Tuesday("Tue", Days.Wednesday.hashCode()),
    Wednesday("Wed", OFFSET + 2);
    public static final int OFFSET = 0;
    Days(String abbr, int index) {}
}
class A {
    public static final int FOO = A.OFFSET + 0;
    public static final int BAR = OFFSET + 1;
    public static final int OFFSET = 0;
}
