package p;

interface Hidden {
    Object value = "inherited";
}

public interface Visible extends Hidden {
}
