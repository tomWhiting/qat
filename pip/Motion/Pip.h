#pragma once

typedef struct { double x, y; } PipPoint;
typedef struct {
    PipPoint face, left, right, lo, hi;
    double open, valid;
} PipPose;

// One character per thread. Coordinates in AppKit screen points.
int pip_aim(double x, double y, double glanceX, double glanceY,
            double minX, double minY, double width, double height);
PipPose pip_frame(double fraction);
double pip_distance(double x, double y, double minX, double minY, double width, double height);
