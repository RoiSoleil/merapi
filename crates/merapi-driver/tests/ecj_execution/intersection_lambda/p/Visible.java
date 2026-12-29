package p;

interface Hidden {
    int value();
}

public interface Visible extends Hidden {
}
