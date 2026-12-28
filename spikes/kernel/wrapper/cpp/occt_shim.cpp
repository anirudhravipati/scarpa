// scarpa kernel spike — OCCT 8.0.2 C++ shim.
//
// Compiled by wrapper/build.rs with the MSVC toolset and linked statically into
// the Rust cdylib (`scarpa_kernel_spike.dll`); the cdylib re-exports the tiny
// C ABI that Blood calls through `extern service` (see src/lib.rs).
//
// Everything here is plain C linkage with scalar arguments and out-pointers so
// the C++/Rust ABI stays trivial. OCCT throws on failure, so every entry point
// catches Standard_Failure and reports it as a negative status instead of
// letting an exception cross the ABI.

// OCCT 8.0.2 header-order rule (found the hard way, see README):
// TopoDS_TShape.hxx holds `NCollection_List<TopoDS_Shape> myShapes` by value
// while TopoDS_Shape is only forward-declared. MSVC instantiates the member
// list's destructor as soon as a class deriving from TopoDS_TShape is
// constructed, so TopoDS_Shape.hxx must be included FIRST, before any other
// topology header, so TopoDS_Shape is complete by the time the list is
// instantiated. Without this, MSVC 14.44 (cl 19.44) and 14.51 (cl 19.51) both
// fail with C2079, in NCollection_TListNode.hxx(65).
#include <TopoDS_Shape.hxx>

#include <Standard_Version.hxx>
#include <Standard_Failure.hxx>

#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

// Status codes shared with src/lib.rs (KernelMeasure.status):
//    0  ok: valid solid, measured
//    1  kernel produced a shape that BRepCheck_Analyzer does not call valid
//   -1  boolean not done (BRepAlgoAPI_Cut::IsDone() == false)
//   -2  loft/solid not done (BRepOffsetAPI_ThruSections::IsDone() == false)
//   -3  kernel produced a null shape
//   -4  kernel threw Standard_Failure
//   -5  bad argument (non-positive radius/height, inverted min/max)

static void measure_shape(const TopoDS_Shape& shape, int* out_status, int* out_faces,
                          double* out_volume, double* out_area) {
    *out_faces = 0;
    *out_volume = 0.0;
    *out_area = 0.0;
    if (shape.IsNull()) {
        *out_status = -3;
        return;
    }
    BRepCheck_Analyzer check(shape);
    *out_status = check.IsValid() ? 0 : 1;
    for (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More(); faces.Next()) {
        (*out_faces)++;
    }
    GProp_GProps volume_props;
    BRepGProp::VolumeProperties(shape, volume_props);
    *out_volume = volume_props.Mass();
    GProp_GProps surface_props;
    BRepGProp::SurfaceProperties(shape, surface_props);
    *out_area = surface_props.Mass();
}

extern "C" int occt_shim_version(void) {
    // 80002 for 8.0.2; decoded by src/lib.rs into "8.0.2".
    return OCC_VERSION_MAJOR * 10000 + OCC_VERSION_MINOR * 100 + OCC_VERSION_MAINTENANCE;
}

extern "C" void occt_shim_box_minus_cylinder(
    double min_x, double min_y, double min_z,
    double max_x, double max_y, double max_z,
    double cx, double cy, double z0, double z1, double radius,
    int* out_status, int* out_faces, double* out_volume, double* out_area) {
    *out_status = -5;
    *out_faces = 0;
    *out_volume = 0.0;
    *out_area = 0.0;
    if (!(max_x > min_x) || !(max_y > min_y) || !(max_z > min_z)) return;
    if (!(radius > 0.0) || !(z1 > z0)) return;
    try {
        TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(min_x, min_y, min_z),
                                               gp_Pnt(max_x, max_y, max_z)).Shape();
        gp_Ax2 axis(gp_Pnt(cx, cy, z0), gp_Dir(0.0, 0.0, 1.0));
        TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(axis, radius, z1 - z0).Shape();
        BRepAlgoAPI_Cut cut(box, cylinder);
        cut.Build();
        if (!cut.IsDone()) {
            *out_status = -1;
            return;
        }
        measure_shape(cut.Shape(), out_status, out_faces, out_volume, out_area);
    } catch (const Standard_Failure&) {
        *out_status = -4;
    }
}

extern "C" void occt_shim_loft_frustum(
    double radius_bottom, double radius_top, double z_bottom, double z_top,
    int* out_status, int* out_faces, double* out_volume, double* out_area) {
    *out_status = -5;
    *out_faces = 0;
    *out_volume = 0.0;
    *out_area = 0.0;
    if (!(radius_bottom > 0.0) || !(radius_top > 0.0) || !(z_top > z_bottom)) return;
    try {
        gp_Ax2 bottom_axis(gp_Pnt(0.0, 0.0, z_bottom), gp_Dir(0.0, 0.0, 1.0));
        gp_Circ bottom_circle(bottom_axis, radius_bottom);
        BRepBuilderAPI_MakeWire bottom_wire(BRepBuilderAPI_MakeEdge(bottom_circle).Edge());

        gp_Ax2 top_axis(gp_Pnt(0.0, 0.0, z_top), gp_Dir(0.0, 0.0, 1.0));
        gp_Circ top_circle(top_axis, radius_top);
        BRepBuilderAPI_MakeWire top_wire(BRepBuilderAPI_MakeEdge(top_circle).Edge());

        // Ruled loft: straight generators between the two circles, i.e. an exact
        // conical frustum, so the closed-form frustum volume/area is the oracle.
        BRepOffsetAPI_ThruSections loft(Standard_True /*isSolid*/, Standard_True /*isRuled*/);
        loft.AddWire(bottom_wire.Wire());
        loft.AddWire(top_wire.Wire());
        loft.Build();
        if (!loft.IsDone()) {
            *out_status = -2;
            return;
        }
        measure_shape(loft.Shape(), out_status, out_faces, out_volume, out_area);
    } catch (const Standard_Failure&) {
        *out_status = -4;
    }
}
